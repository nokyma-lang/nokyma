pub mod auth;
pub mod caps;
pub mod config;
pub mod core;
pub mod crypto;
pub mod docs_catalog;
pub mod failure;
pub mod fs;
pub mod http;
pub mod i18n;
pub mod json;
pub mod json_doc;
pub mod kv_tx;
pub mod mongodb;
pub mod net_raw;
pub mod observability;
pub mod postgres;
pub mod protocols;
pub mod queue;
pub mod regex_nfa;
pub mod security;
pub mod tensor;
pub mod validation;

use crate::frontend::ast::{FieldDecl, LinearQualifier, TypeExpr, Variant};
use crate::runtime::vm::{MemoryStats, Value, VmLimits};

/// Firma estática para funciones nativas de tipos fijos en `src/stdlib/`.
#[derive(Debug, Clone)]
pub struct StdlibSignature {
    pub name: &'static str,
    pub params: Vec<TypeExpr>,
    pub return_type: TypeExpr,
}

pub fn t_simple(name: &str) -> TypeExpr {
    TypeExpr::Simple {
        qualifier: None,
        name: name.into(),
        generics: vec![],
    }
}

pub fn t_unique(name: &str) -> TypeExpr {
    TypeExpr::Simple {
        qualifier: Some(LinearQualifier::Unique),
        name: name.into(),
        generics: vec![],
    }
}

pub fn t_borrow(name: &str) -> TypeExpr {
    TypeExpr::Simple {
        qualifier: Some(LinearQualifier::Borrow),
        name: name.into(),
        generics: vec![],
    }
}

pub fn t_borrow_mut(name: &str) -> TypeExpr {
    TypeExpr::Simple {
        qualifier: Some(LinearQualifier::MutableBorrow),
        name: name.into(),
        generics: vec![],
    }
}

pub fn t_list(inner: TypeExpr) -> TypeExpr {
    TypeExpr::Simple {
        qualifier: None,
        name: "List".into(),
        generics: vec![inner],
    }
}

pub fn t_option(inner: TypeExpr) -> TypeExpr {
    TypeExpr::Simple {
        qualifier: None,
        name: "Option".into(),
        generics: vec![inner],
    }
}

pub fn t_result(ok: TypeExpr, err: TypeExpr) -> TypeExpr {
    TypeExpr::Simple {
        qualifier: None,
        name: "Result".into(),
        generics: vec![ok, err],
    }
}

pub fn t_driver_result(ok: TypeExpr) -> TypeExpr {
    t_result(ok, t_simple("DriverError"))
}

/// Structs predeclarados en la plataforma Nokyma (ej. `DecodeError` para `json_decode[T]`).
pub fn builtin_structs() -> Vec<(&'static str, Vec<FieldDecl>)> {
    vec![(
        "DecodeError",
        vec![
            FieldDecl {
                name: "path".into(),
                type_expr: t_simple("String"),
                constraint: None,
            },
            FieldDecl {
                name: "expected".into(),
                type_expr: t_simple("String"),
                constraint: None,
            },
            FieldDecl {
                name: "found".into(),
                type_expr: t_simple("String"),
                constraint: None,
            },
            FieldDecl {
                name: "message".into(),
                type_expr: t_simple("String"),
                constraint: None,
            },
        ],
    )]
}

/// Tipos nativos opacos (capacidades y recursos) reconocidos estáticamente por el compilador.
pub fn builtin_opaque_types() -> &'static [&'static str] {
    &[
        "FsCap",
        "NetCap",
        "EnvCap",
        "ConfigCap",
        "ClockCap",
        "RandCap",
        "StdioCap",
        "Money",
        "JsonDoc",
        "Matrix",
        "KvStore",
        "KvTx",
        "HttpListener",
        "HttpReply",
        "QueueCap",
        "QueueMsg",
        "SftpCap",
        "EmailCap",
        "PgCap",
        "PgTx",
        "MongoCap",
        "TcpConn",
        "CancellationToken",
        "Fn",
    ]
}

/// Parámetros genéricos de los tipos suma predeclarados (solo los que son genéricos).
///
/// Un programa de usuario puede redeclarar cualquiera de estos tipos; su declaración
/// ensombrece (shadowing) la predeclarada, incluidos sus parámetros genéricos.
pub fn builtin_enum_generics() -> Vec<(&'static str, Vec<String>)> {
    vec![
        ("Result", vec!["T".into(), "E".into()]),
        ("Option", vec!["T".into()]),
        ("ChannelRecvOutcome", vec!["T".into()]),
    ]
}

/// Tipos suma (ADTs) predeclarados en la plataforma Nokyma para manejo seguro sin excepciones.
pub fn builtin_enums() -> Vec<(&'static str, Vec<Variant>)> {
    vec![
        // Fase 28 (#110): resultado recuperable genérico canónico.
        (
            "Result",
            vec![
                Variant {
                    name: "Ok".into(),
                    parameters: vec![t_simple("T")],
                },
                Variant {
                    name: "Err".into(),
                    parameters: vec![t_simple("E")],
                },
            ],
        ),
        // Tipo opcional genérico canónico: ausencia de valor no es un error.
        (
            "Option",
            vec![
                Variant {
                    name: "Some".into(),
                    parameters: vec![t_simple("T")],
                },
                Variant {
                    name: "None".into(),
                    parameters: vec![],
                },
            ],
        ),
        // Fase 28 (#111): outcomes explícitos para operaciones cancelables de canal.
        (
            "ChannelSendOutcome",
            vec![
                Variant {
                    name: "Sent".into(),
                    parameters: vec![],
                },
                Variant {
                    name: "Cancelled".into(),
                    parameters: vec![],
                },
            ],
        ),
        (
            "ChannelRecvOutcome",
            vec![
                Variant {
                    name: "Received".into(),
                    parameters: vec![t_simple("T")],
                },
                Variant {
                    name: "Cancelled".into(),
                    parameters: vec![],
                },
                Variant {
                    name: "TimedOut".into(),
                    parameters: vec![],
                },
            ],
        ),
        // Fase 28 (#110): categoría estable y cerrada de fallos recuperables de drivers.
        (
            "ErrorKind",
            failure::ErrorKind::ALL
                .iter()
                .map(|k| Variant {
                    name: k.variant_name().into(),
                    parameters: vec![],
                })
                .collect(),
        ),
        // Fase 28 (#110): registro de error común de drivers (categoría + contexto redactado).
        (
            "DriverError",
            vec![Variant {
                name: "Failure".into(),
                parameters: vec![t_simple("ErrorKind"), t_simple("String")],
            }],
        ),
        (
            "EnvelopeResult",
            vec![
                Variant {
                    name: "Verified".into(),
                    parameters: vec![t_simple("String"), t_simple("Int"), t_simple("String")],
                },
                Variant {
                    name: "Rejected".into(),
                    parameters: vec![t_simple("String")],
                },
            ],
        ),
        (
            "HttpResult",
            vec![
                Variant {
                    name: "HttpOk".into(),
                    parameters: vec![t_simple("Int"), t_simple("String")],
                },
                Variant {
                    name: "HttpErr".into(),
                    parameters: vec![t_simple("String")],
                },
            ],
        ),
        (
            "HttpInbound",
            vec![Variant {
                name: "HttpReq".into(),
                parameters: vec![
                    t_simple("String"),
                    t_simple("String"),
                    t_simple("String"),
                    t_simple("String"),
                    t_unique("HttpReply"),
                ],
            }],
        ),
        (
            "HttpInboundReq",
            vec![Variant {
                name: "HttpReqFull".into(),
                parameters: vec![
                    t_simple("String"),
                    t_simple("String"),
                    t_simple("String"),
                    t_simple("String"),
                    t_simple("String"),
                    t_unique("HttpReply"),
                ],
            }],
        ),
        (
            "QueueLease",
            vec![
                Variant {
                    name: "QueueItem".into(),
                    parameters: vec![t_unique("QueueMsg")],
                },
                Variant {
                    name: "QueueEmpty".into(),
                    parameters: vec![],
                },
            ],
        ),
        (
            "JsonParseResult",
            vec![
                Variant {
                    name: "JsonOk".into(),
                    parameters: vec![t_simple("JsonDoc")],
                },
                Variant {
                    name: "JsonInvalid".into(),
                    parameters: vec![t_simple("String")],
                },
            ],
        ),
        (
            "PgCommitResult",
            vec![
                Variant {
                    name: "Ok".into(),
                    parameters: vec![t_simple("Bool")],
                },
                Variant {
                    name: "Err".into(),
                    parameters: vec![t_simple("String")],
                },
            ],
        ),
    ]
}

/// Lista de identificadores reservados en el entorno base para funciones stdlib polimórficas y fijas.
pub fn all_builtin_names() -> Vec<&'static str> {
    let mut names = vec![
        "map_new",
        "map_set",
        "map_get",
        "map_get_or",
        "map_get_opt",
        "map_values",
        "map_has",
        "map_remove",
        "map_keys",
        "map_len",
        "list_get",
        "list_slice",
        "list_concat",
        "list_reverse",
        "list_contains",
        "list_index_of",
        "list_sort",
        "list_dedup",
        "abs",
        "hash",
        "min",
        "max",
        "clamp",
        "assert",
        "print",
        "to_string",
        "json_stringify",
        "json_encode",
        "json_decode",
        "http_json",
        "to_int",
        "to_float",
        "err_context",
        "channel",
        "channel_bounded",
        "send",
        "recv",
        "recv_timeout_or",
        "send_cancelable",
        "recv_cancelable",
        "recv_timeout_cancelable",
    ];
    for sig in fixed_signatures() {
        names.push(sig.name);
    }
    names
}

/// Firmas estáticas exactas de las primitivas de stdlib.
pub fn fixed_signatures() -> Vec<StdlibSignature> {
    vec![
        StdlibSignature {
            name: "current_cancel_token",
            params: vec![],
            return_type: t_simple("CancellationToken"),
        },
        StdlibSignature {
            name: "is_cancelled",
            params: vec![t_simple("CancellationToken")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "cancel_token",
            params: vec![t_simple("CancellationToken")],
            return_type: t_simple("Unit"),
        },
        StdlibSignature {
            name: "sleep_ms",
            params: vec![t_simple("Int")],
            return_type: t_simple("Unit"),
        },
        // Tensores legacy (v1.0)
        StdlibSignature {
            name: "normalize",
            params: vec![t_unique("Tensor")],
            return_type: t_unique("Tensor"),
        },
        StdlibSignature {
            name: "compute",
            params: vec![t_unique("Tensor"), t_simple("Int")],
            return_type: t_unique("Tensor"),
        },
        StdlibSignature {
            name: "calculate_metrics",
            params: vec![t_borrow("Tensor")],
            return_type: t_simple("Unit"),
        },
        // Utilidades de Strings para enrutamiento REST (Hito 2.7)
        StdlibSignature {
            name: "str_starts_with",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "str_slice",
            params: vec![t_simple("String"), t_simple("Int"), t_simple("Int")],
            return_type: t_simple("String"),
        },
        // Capacidades sin autoridad ambiental (Hito 2.2 + EnvCap Hito 2.7)
        StdlibSignature {
            name: "fs_sandbox",
            params: vec![t_simple("String")],
            return_type: t_simple("FsCap"),
        },
        StdlibSignature {
            name: "fs_narrow",
            params: vec![t_borrow("FsCap"), t_simple("String")],
            return_type: t_simple("FsCap"),
        },
        StdlibSignature {
            name: "fs_readonly",
            params: vec![t_borrow("FsCap")],
            return_type: t_simple("FsCap"),
        },
        StdlibSignature {
            name: "fs_is_readonly",
            params: vec![t_borrow("FsCap")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "net_sandbox",
            params: vec![t_list(t_simple("String"))],
            return_type: t_simple("NetCap"),
        },
        StdlibSignature {
            name: "net_narrow",
            params: vec![t_borrow("NetCap"), t_list(t_simple("String"))],
            return_type: t_simple("NetCap"),
        },
        StdlibSignature {
            name: "net_allows",
            params: vec![t_borrow("NetCap"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "env_sandbox",
            params: vec![t_list(t_simple("String"))],
            return_type: t_simple("EnvCap"),
        },
        StdlibSignature {
            name: "env_get_or",
            params: vec![t_borrow("EnvCap"), t_simple("String"), t_simple("String")],
            return_type: t_simple("String"),
        },
        // Criptografía e integridad entre agentes (Hito 2.2)
        StdlibSignature {
            name: "sha256",
            params: vec![t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "hmac_sha256",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "constant_time_eq",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "seal_envelope",
            params: vec![
                t_simple("String"),
                t_simple("String"),
                t_simple("Int"),
                t_simple("String"),
            ],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "verify_envelope",
            params: vec![t_simple("String"), t_simple("String"), t_simple("Int")],
            return_type: t_simple("EnvelopeResult"),
        },
        // Motor Matricial 2D Contiguo + Perceus In-Place (Hito 2.3)
        StdlibSignature {
            name: "matrix_zeros",
            params: vec![t_simple("Int"), t_simple("Int")],
            return_type: t_unique("Matrix"),
        },
        StdlibSignature {
            name: "matrix_fill",
            params: vec![t_simple("Int"), t_simple("Int"), t_simple("Float")],
            return_type: t_unique("Matrix"),
        },
        StdlibSignature {
            name: "matrix_identity",
            params: vec![t_simple("Int")],
            return_type: t_unique("Matrix"),
        },
        StdlibSignature {
            name: "matrix_from_list",
            params: vec![t_simple("Int"), t_simple("Int"), t_list(t_simple("Float"))],
            return_type: t_unique("Matrix"),
        },
        StdlibSignature {
            name: "matrix_to_list",
            params: vec![t_borrow("Matrix")],
            return_type: t_list(t_simple("Float")),
        },
        StdlibSignature {
            name: "matrix_rows",
            params: vec![t_borrow("Matrix")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "matrix_cols",
            params: vec![t_borrow("Matrix")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "matrix_get",
            params: vec![t_borrow("Matrix"), t_simple("Int"), t_simple("Int")],
            return_type: t_simple("Float"),
        },
        StdlibSignature {
            name: "matrix_set",
            params: vec![
                t_unique("Matrix"),
                t_simple("Int"),
                t_simple("Int"),
                t_simple("Float"),
            ],
            return_type: t_unique("Matrix"),
        },
        StdlibSignature {
            name: "matrix_scale",
            params: vec![t_unique("Matrix"), t_simple("Float")],
            return_type: t_unique("Matrix"),
        },
        StdlibSignature {
            name: "matrix_relu",
            params: vec![t_unique("Matrix")],
            return_type: t_unique("Matrix"),
        },
        StdlibSignature {
            name: "matrix_add",
            params: vec![t_unique("Matrix"), t_borrow("Matrix")],
            return_type: t_unique("Matrix"),
        },
        StdlibSignature {
            name: "matrix_sub",
            params: vec![t_unique("Matrix"), t_borrow("Matrix")],
            return_type: t_unique("Matrix"),
        },
        StdlibSignature {
            name: "matrix_hadamard",
            params: vec![t_unique("Matrix"), t_borrow("Matrix")],
            return_type: t_unique("Matrix"),
        },
        StdlibSignature {
            name: "matrix_matmul",
            params: vec![t_borrow("Matrix"), t_borrow("Matrix")],
            return_type: t_unique("Matrix"),
        },
        StdlibSignature {
            name: "matrix_transpose",
            params: vec![t_borrow("Matrix")],
            return_type: t_unique("Matrix"),
        },
        StdlibSignature {
            name: "matrix_sum",
            params: vec![t_borrow("Matrix")],
            return_type: t_simple("Float"),
        },
        StdlibSignature {
            name: "matrix_dot",
            params: vec![t_borrow("Matrix"), t_borrow("Matrix")],
            return_type: t_simple("Float"),
        },
        // Ficheros Sandboxed con FsCap (Hito 2.4)
        StdlibSignature {
            name: "fs_write_text",
            params: vec![t_borrow("FsCap"), t_simple("String"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "fs_append_text",
            params: vec![t_borrow("FsCap"), t_simple("String"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "fs_read_text",
            params: vec![t_borrow("FsCap"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "fs_exists",
            params: vec![t_borrow("FsCap"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "fs_delete",
            params: vec![t_borrow("FsCap"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "fs_list_dir",
            params: vec![t_borrow("FsCap"), t_simple("String")],
            return_type: t_list(t_simple("String")),
        },
        // JSON Canónico Determinista + Arrays (Hito 2.4 / 2.7)
        StdlibSignature {
            name: "json_valid",
            params: vec![t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "json_canonicalize",
            params: vec![t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "json_has_key",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "json_get_str",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "json_get_int",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "json_get_float",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("Float"),
        },
        StdlibSignature {
            name: "json_get_bool",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "json_array_len",
            params: vec![t_simple("String")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "json_array_get",
            params: vec![t_simple("String"), t_simple("Int")],
            return_type: t_simple("String"),
        },
        // Transacciones Lineales KV en Memoria con Rollback Automático en Drop (Hito 2.4)
        StdlibSignature {
            name: "kv_open",
            params: vec![],
            return_type: t_simple("KvStore"),
        },
        StdlibSignature {
            name: "kv_get",
            params: vec![t_borrow("KvStore"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "kv_has",
            params: vec![t_borrow("KvStore"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "kv_len",
            params: vec![t_borrow("KvStore")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "kv_commit_count",
            params: vec![t_borrow("KvStore")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "kv_rollback_count",
            params: vec![t_borrow("KvStore")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "kv_begin",
            params: vec![t_borrow("KvStore")],
            return_type: t_unique("KvTx"),
        },
        StdlibSignature {
            name: "kv_tx_put",
            params: vec![t_unique("KvTx"), t_simple("String"), t_simple("String")],
            return_type: t_unique("KvTx"),
        },
        StdlibSignature {
            name: "kv_tx_delete",
            params: vec![t_unique("KvTx"), t_simple("String")],
            return_type: t_unique("KvTx"),
        },
        StdlibSignature {
            name: "kv_commit",
            params: vec![t_unique("KvTx")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "kv_rollback",
            params: vec![t_unique("KvTx")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "kv_save_snapshot",
            params: vec![t_borrow("KvStore"), t_borrow("FsCap"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "kv_load_snapshot",
            params: vec![t_borrow("FsCap"), t_simple("String")],
            return_type: t_simple("KvStore"),
        },
        // HTTP/1.1 Cliente y Servidor REST completo sobre Sockets Reales con NetCap (Hito 2.5 / 2.7)
        StdlibSignature {
            name: "http_listen",
            params: vec![t_borrow("NetCap"), t_simple("String")],
            return_type: t_simple("HttpListener"),
        },
        StdlibSignature {
            name: "http_listener_addr",
            params: vec![t_borrow("HttpListener")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "http_accept_once",
            params: vec![t_borrow("HttpListener")],
            return_type: t_simple("HttpInbound"),
        },
        StdlibSignature {
            name: "http_accept_req",
            params: vec![t_borrow("HttpListener")],
            return_type: t_simple("HttpInboundReq"),
        },
        StdlibSignature {
            name: "http_respond",
            params: vec![t_unique("HttpReply"), t_simple("Int"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "http_get",
            params: vec![t_borrow("NetCap"), t_simple("String")],
            return_type: t_simple("HttpResult"),
        },
        StdlibSignature {
            name: "http_post_json",
            params: vec![
                t_borrow("NetCap"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_simple("HttpResult"),
        },
        StdlibSignature {
            name: "http_put_json",
            params: vec![
                t_borrow("NetCap"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_simple("HttpResult"),
        },
        StdlibSignature {
            name: "http_delete",
            params: vec![t_borrow("NetCap"), t_simple("String"), t_simple("String")],
            return_type: t_simple("HttpResult"),
        },
        StdlibSignature {
            name: "http_request",
            params: vec![
                t_borrow("NetCap"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_simple("HttpResult"),
        },
        // Colas Multi-Agente con Ack/Nack en Drop + Dead-Letter Queue (Hito 2.5)
        StdlibSignature {
            name: "queue_open",
            params: vec![t_simple("Int")],
            return_type: t_simple("QueueCap"),
        },
        StdlibSignature {
            name: "queue_open_durable",
            params: vec![t_borrow("FsCap"), t_simple("String"), t_simple("Int")],
            return_type: t_simple("QueueCap"),
        },
        StdlibSignature {
            name: "queue_open_pg",
            params: vec![t_borrow("PgCap"), t_simple("String"), t_simple("Int")],
            return_type: t_simple("QueueCap"),
        },
        StdlibSignature {
            name: "queue_push",
            params: vec![t_borrow("QueueCap"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "queue_push_idempotent",
            params: vec![
                t_borrow("QueueCap"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "queue_lease",
            params: vec![t_borrow("QueueCap")],
            return_type: t_simple("QueueLease"),
        },
        StdlibSignature {
            name: "queue_msg_body",
            params: vec![t_borrow("QueueMsg")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "queue_msg_traceparent",
            params: vec![t_borrow("QueueMsg")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "queue_msg_idempotency_key",
            params: vec![t_borrow("QueueMsg")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "queue_msg_attempts",
            params: vec![t_borrow("QueueMsg")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "queue_ack",
            params: vec![t_unique("QueueMsg")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "queue_nack",
            params: vec![t_unique("QueueMsg")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "queue_len",
            params: vec![t_borrow("QueueCap")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "queue_dlq_len",
            params: vec![t_borrow("QueueCap")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "queue_acked_count",
            params: vec![t_borrow("QueueCap")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "queue_requeued_count",
            params: vec![t_borrow("QueueCap")],
            return_type: t_simple("Int"),
        },
        // Protocolos SFTP (con SHA-256 sidecar) y Email Anti-Exfiltración (Hito 2.5)
        StdlibSignature {
            name: "sftp_connect",
            params: vec![t_borrow("NetCap"), t_simple("String"), t_borrow("FsCap")],
            return_type: t_simple("SftpCap"),
        },
        StdlibSignature {
            name: "sftp_put",
            params: vec![t_borrow("SftpCap"), t_simple("String"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "sftp_get",
            params: vec![t_borrow("SftpCap"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "sftp_list",
            params: vec![t_borrow("SftpCap"), t_simple("String")],
            return_type: t_list(t_simple("String")),
        },
        StdlibSignature {
            name: "email_sandbox",
            params: vec![
                t_borrow("NetCap"),
                t_simple("String"),
                t_list(t_simple("String")),
                t_borrow("FsCap"),
            ],
            return_type: t_simple("EmailCap"),
        },
        StdlibSignature {
            name: "email_send",
            params: vec![
                t_borrow("EmailCap"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "email_sent_count",
            params: vec![t_borrow("EmailCap")],
            return_type: t_simple("Int"),
        },
        // Driver Nativo PostgreSQL v3.0 + Transacciones Lineales unique PgTx (Hito 2.7)
        StdlibSignature {
            name: "pg_connect",
            params: vec![
                t_borrow("NetCap"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_simple("PgCap"),
        },
        StdlibSignature {
            name: "pg_exec",
            params: vec![
                t_borrow("PgCap"),
                t_simple("String"),
                t_list(t_simple("String")),
            ],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "pg_query_json",
            params: vec![
                t_borrow("PgCap"),
                t_simple("String"),
                t_list(t_simple("String")),
            ],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "pg_begin",
            params: vec![t_borrow("PgCap")],
            return_type: t_unique("PgTx"),
        },
        StdlibSignature {
            name: "pg_tx_exec",
            params: vec![
                t_unique("PgTx"),
                t_simple("String"),
                t_list(t_simple("String")),
            ],
            return_type: t_unique("PgTx"),
        },
        StdlibSignature {
            name: "pg_tx_query_json",
            params: vec![
                t_borrow("PgTx"),
                t_simple("String"),
                t_list(t_simple("String")),
            ],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "pg_commit",
            params: vec![t_unique("PgTx")],
            return_type: t_simple("PgCommitResult"),
        },
        StdlibSignature {
            name: "pg_rollback",
            params: vec![t_unique("PgTx")],
            return_type: t_simple("Bool"),
        },
        // Driver Nativo MongoDB OP_MSG + BSON para Proyección CQRS (Hito 2.7)
        StdlibSignature {
            name: "mongo_connect",
            params: vec![t_borrow("NetCap"), t_simple("String"), t_simple("String")],
            return_type: t_simple("MongoCap"),
        },
        StdlibSignature {
            name: "mongo_upsert_doc",
            params: vec![
                t_borrow("MongoCap"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "mongo_find_one",
            params: vec![t_borrow("MongoCap"), t_simple("String"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "mongo_find_all",
            params: vec![t_borrow("MongoCap"), t_simple("String"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "mongo_delete_one",
            params: vec![t_borrow("MongoCap"), t_simple("String"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        // Configuración Empresarial Multi-Stage CI/CD con ConfigCap (Hito 3.2)
        StdlibSignature {
            name: "config_load",
            params: vec![t_borrow("FsCap"), t_borrow("EnvCap"), t_simple("String")],
            return_type: t_simple("ConfigCap"),
        },
        StdlibSignature {
            name: "config_stage",
            params: vec![t_borrow("ConfigCap")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "config_has",
            params: vec![t_borrow("ConfigCap"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "config_str",
            params: vec![t_borrow("ConfigCap"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "config_int",
            params: vec![t_borrow("ConfigCap"), t_simple("String")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "config_float",
            params: vec![t_borrow("ConfigCap"), t_simple("String")],
            return_type: t_simple("Float"),
        },
        StdlibSignature {
            name: "config_bool",
            params: vec![t_borrow("ConfigCap"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        // Motor JSON de Pasada Única O(1) (JsonDoc) y Consultas SQL Directas (Hito 3.5)
        StdlibSignature {
            name: "json_parse",
            params: vec![t_simple("String")],
            return_type: t_simple("JsonParseResult"),
        },
        StdlibSignature {
            name: "jdoc_has",
            params: vec![t_borrow("JsonDoc"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "jdoc_has_all",
            params: vec![t_borrow("JsonDoc"), t_list(t_simple("String"))],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "jdoc_str",
            params: vec![t_borrow("JsonDoc"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "jdoc_str_or",
            params: vec![t_borrow("JsonDoc"), t_simple("String"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "jdoc_int",
            params: vec![t_borrow("JsonDoc"), t_simple("String")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "jdoc_int_or",
            params: vec![t_borrow("JsonDoc"), t_simple("String"), t_simple("Int")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "jdoc_float",
            params: vec![t_borrow("JsonDoc"), t_simple("String")],
            return_type: t_simple("Float"),
        },
        StdlibSignature {
            name: "jdoc_float_or",
            params: vec![t_borrow("JsonDoc"), t_simple("String"), t_simple("Float")],
            return_type: t_simple("Float"),
        },
        StdlibSignature {
            name: "jdoc_bool",
            params: vec![t_borrow("JsonDoc"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "jdoc_bool_or",
            params: vec![t_borrow("JsonDoc"), t_simple("String"), t_simple("Bool")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "jdoc_len",
            params: vec![t_borrow("JsonDoc")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "jdoc_get",
            params: vec![t_borrow("JsonDoc"), t_simple("String")],
            return_type: t_simple("JsonDoc"),
        },
        StdlibSignature {
            name: "jdoc_at",
            params: vec![t_borrow("JsonDoc"), t_simple("Int")],
            return_type: t_simple("JsonDoc"),
        },
        StdlibSignature {
            name: "jdoc_to_json",
            params: vec![t_borrow("JsonDoc")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "pg_query_doc",
            params: vec![
                t_borrow("PgCap"),
                t_simple("String"),
                t_list(t_simple("String")),
            ],
            return_type: t_simple("JsonDoc"),
        },
        StdlibSignature {
            name: "pg_tx_query_doc",
            params: vec![
                t_borrow("PgTx"),
                t_simple("String"),
                t_list(t_simple("String")),
            ],
            return_type: t_simple("JsonDoc"),
        },
        StdlibSignature {
            name: "ed25519_public_key",
            params: vec![t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "ed25519_sign",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "ed25519_verify",
            params: vec![t_simple("String"), t_simple("String"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "sign_cap_from_seed",
            params: vec![t_simple("String")],
            return_type: t_simple("SignCap"),
        },
        StdlibSignature {
            name: "sign_cap_public_key",
            params: vec![t_borrow("SignCap")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "sign_cap_sign",
            params: vec![t_borrow("SignCap"), t_simple("String")],
            return_type: t_simple("String"),
        },
        // Internacionalización, Reloj Determinista (ClockCap) y Dinero Exacto ISO 4217 (Hito 6.2)
        StdlibSignature {
            name: "clock_system",
            params: vec![],
            return_type: t_simple("ClockCap"),
        },
        StdlibSignature {
            name: "clock_fixed",
            params: vec![t_simple("Int")],
            return_type: t_simple("ClockCap"),
        },
        StdlibSignature {
            name: "clock_now_ms",
            params: vec![t_borrow("ClockCap")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "money_parse",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("Money"),
        },
        StdlibSignature {
            name: "money_from_minor",
            params: vec![t_simple("Int"), t_simple("String")],
            return_type: t_simple("Money"),
        },
        StdlibSignature {
            name: "money_minor",
            params: vec![t_borrow("Money")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "money_currency",
            params: vec![t_borrow("Money")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "money_add",
            params: vec![t_borrow("Money"), t_borrow("Money")],
            return_type: t_simple("Money"),
        },
        StdlibSignature {
            name: "money_sub",
            params: vec![t_borrow("Money"), t_borrow("Money")],
            return_type: t_simple("Money"),
        },
        StdlibSignature {
            name: "money_mul",
            params: vec![t_borrow("Money"), t_simple("String")],
            return_type: t_simple("Money"),
        },
        StdlibSignature {
            name: "money_convert",
            params: vec![t_borrow("Money"), t_simple("String"), t_simple("String")],
            return_type: t_simple("Money"),
        },
        StdlibSignature {
            name: "money_to_decimal",
            params: vec![t_borrow("Money")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "money_format",
            params: vec![t_simple("String"), t_borrow("Money"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "i18n_format_int",
            params: vec![t_simple("String"), t_simple("Int")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "i18n_format_decimal",
            params: vec![
                t_simple("String"),
                t_simple("Float"),
                t_simple("Int"),
                t_simple("Int"),
            ],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "i18n_format_percent",
            params: vec![t_simple("String"), t_simple("Float"), t_simple("Int")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "i18n_parse_iso8601",
            params: vec![t_simple("String")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "i18n_format_iso8601",
            params: vec![t_simple("Int"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "i18n_format_date",
            params: vec![
                t_simple("String"),
                t_simple("Int"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "i18n_format_datetime",
            params: vec![
                t_simple("String"),
                t_simple("Int"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "i18n_relative_time",
            params: vec![t_simple("String"), t_simple("Int")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "i18n_tz_offset",
            params: vec![t_simple("String"), t_simple("Int")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "i18n_plural_category",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "i18n_format_message",
            params: vec![t_simple("String"), t_simple("String"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "i18n_negotiate_lang",
            params: vec![
                t_simple("String"),
                t_list(t_simple("String")),
                t_simple("String"),
            ],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "i18n_collate_cmp",
            params: vec![t_simple("String"), t_simple("String"), t_simple("String")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "i18n_fold_diacritics",
            params: vec![t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "log_json",
            params: vec![t_simple("String"), t_simple("String"), t_simple("Map")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "metric_inc",
            params: vec![t_simple("String"), t_simple("Int")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "metric_observe",
            params: vec![t_simple("String"), t_simple("Float")],
            return_type: t_simple("Float"),
        },
        StdlibSignature {
            name: "metrics_prometheus",
            params: vec![],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "pg_pool_stats",
            params: vec![t_simple("PgCap")],
            return_type: t_simple("Map"),
        },
        StdlibSignature {
            name: "tcp_connect",
            params: vec![t_simple("NetCap"), t_simple("String")],
            return_type: t_simple("TcpConn"),
        },
        StdlibSignature {
            name: "tcp_write",
            params: vec![t_simple("TcpConn"), t_simple("String")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "tcp_read",
            params: vec![t_simple("TcpConn"), t_simple("Int")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "tcp_close",
            params: vec![t_simple("TcpConn")],
            return_type: t_simple("Unit"),
        },
        StdlibSignature {
            name: "str_contains",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "str_index_of",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "str_trim",
            params: vec![t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "str_split",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_list(t_simple("String")),
        },
        StdlibSignature {
            name: "str_is_email",
            params: vec![t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "str_is_uuid",
            params: vec![t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "str_is_alnum",
            params: vec![t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "val_new",
            params: vec![],
            return_type: t_list(t_simple("String")),
        },
        StdlibSignature {
            name: "val_check",
            params: vec![
                t_list(t_simple("String")),
                t_simple("String"),
                t_simple("Bool"),
                t_simple("String"),
            ],
            return_type: t_list(t_simple("String")),
        },
        StdlibSignature {
            name: "val_is_ok",
            params: vec![t_list(t_simple("String"))],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "val_errors_json_i18n",
            params: vec![t_list(t_simple("String")), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "http_aot_bind",
            params: vec![t_simple("String")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "http_aot_addr",
            params: vec![t_simple("Int")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "http_aot_serve_once",
            params: vec![t_simple("Int"), t_simple("Int"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "http_aot_close",
            params: vec![t_simple("Int")],
            return_type: t_simple("Unit"),
        },
        StdlibSignature {
            name: "jwt_sign_hs256",
            params: vec![
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
                t_simple("Int"),
                t_simple("ClockCap"),
            ],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "jwt_verify_hs256",
            params: vec![t_simple("String"), t_simple("String"), t_simple("ClockCap")],
            return_type: t_simple("Map"),
        },
        StdlibSignature {
            name: "jwt_sign_eddsa",
            params: vec![
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
                t_simple("Int"),
                t_simple("ClockCap"),
            ],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "jwt_verify_eddsa",
            params: vec![t_simple("String"), t_simple("String"), t_simple("ClockCap")],
            return_type: t_simple("Map"),
        },
        StdlibSignature {
            name: "password_hash",
            params: vec![t_simple("String"), t_simple("String"), t_simple("Int")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "password_verify",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "auth_error_json_i18n",
            params: vec![t_simple("Int"), t_simple("String"), t_simple("String")],
            return_type: t_simple("String"),
        },
        // Fase 28 (#112): Contratos recuperables Result[T, DriverError] y borrow mut PgTx
        StdlibSignature {
            name: "pg_connect_try",
            params: vec![
                t_borrow("NetCap"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_driver_result(t_simple("PgCap")),
        },
        StdlibSignature {
            name: "pg_exec_try",
            params: vec![
                t_borrow("PgCap"),
                t_simple("String"),
                t_list(t_simple("String")),
            ],
            return_type: t_driver_result(t_simple("Int")),
        },
        StdlibSignature {
            name: "pg_query_json_try",
            params: vec![
                t_borrow("PgCap"),
                t_simple("String"),
                t_list(t_simple("String")),
            ],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "pg_query_doc_try",
            params: vec![
                t_borrow("PgCap"),
                t_simple("String"),
                t_list(t_simple("String")),
            ],
            return_type: t_driver_result(t_simple("JsonDoc")),
        },
        StdlibSignature {
            name: "pg_begin_try",
            params: vec![t_borrow("PgCap")],
            return_type: t_driver_result(t_unique("PgTx")),
        },
        StdlibSignature {
            name: "pg_tx_exec_try",
            params: vec![
                t_borrow_mut("PgTx"),
                t_simple("String"),
                t_list(t_simple("String")),
            ],
            return_type: t_driver_result(t_simple("Int")),
        },
        StdlibSignature {
            name: "pg_tx_query_json_try",
            params: vec![
                t_borrow_mut("PgTx"),
                t_simple("String"),
                t_list(t_simple("String")),
            ],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "pg_tx_query_doc_try",
            params: vec![
                t_borrow_mut("PgTx"),
                t_simple("String"),
                t_list(t_simple("String")),
            ],
            return_type: t_driver_result(t_simple("JsonDoc")),
        },
        StdlibSignature {
            name: "pg_commit_try",
            params: vec![t_unique("PgTx")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "pg_rollback_try",
            params: vec![t_unique("PgTx")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "mongo_connect_try",
            params: vec![t_borrow("NetCap"), t_simple("String"), t_simple("String")],
            return_type: t_driver_result(t_simple("MongoCap")),
        },
        StdlibSignature {
            name: "mongo_upsert_doc_try",
            params: vec![
                t_borrow("MongoCap"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "mongo_find_one_try",
            params: vec![t_borrow("MongoCap"), t_simple("String"), t_simple("String")],
            return_type: t_driver_result(t_option(t_simple("String"))),
        },
        StdlibSignature {
            name: "mongo_find_all_try",
            params: vec![t_borrow("MongoCap"), t_simple("String"), t_simple("String")],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "mongo_delete_one_try",
            params: vec![t_borrow("MongoCap"), t_simple("String"), t_simple("String")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "fs_write_text_try",
            params: vec![t_borrow("FsCap"), t_simple("String"), t_simple("String")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "fs_append_text_try",
            params: vec![t_borrow("FsCap"), t_simple("String"), t_simple("String")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "fs_read_text_try",
            params: vec![t_borrow("FsCap"), t_simple("String")],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "fs_exists_try",
            params: vec![t_borrow("FsCap"), t_simple("String")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "fs_delete_try",
            params: vec![t_borrow("FsCap"), t_simple("String")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "fs_list_dir_try",
            params: vec![t_borrow("FsCap"), t_simple("String")],
            return_type: t_driver_result(t_list(t_simple("String"))),
        },
        StdlibSignature {
            name: "http_get_try",
            params: vec![t_borrow("NetCap"), t_simple("String")],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "http_post_json_try",
            params: vec![t_borrow("NetCap"), t_simple("String"), t_simple("String")],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "http_listen_try",
            params: vec![t_borrow("NetCap"), t_simple("String")],
            return_type: t_driver_result(t_simple("HttpListener")),
        },
        StdlibSignature {
            name: "http_accept_req_try",
            params: vec![t_borrow("HttpListener")],
            return_type: t_driver_result(t_simple("HttpInboundReq")),
        },
        StdlibSignature {
            name: "http_respond_try",
            params: vec![t_unique("HttpReply"), t_simple("Int"), t_simple("String")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "tcp_connect_try",
            params: vec![t_borrow("NetCap"), t_simple("String")],
            return_type: t_driver_result(t_simple("TcpConn")),
        },
        StdlibSignature {
            name: "tcp_write_try",
            params: vec![t_borrow("TcpConn"), t_simple("String")],
            return_type: t_driver_result(t_simple("Int")),
        },
        StdlibSignature {
            name: "tcp_read_try",
            params: vec![t_borrow("TcpConn"), t_simple("Int")],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "kv_begin_try",
            params: vec![t_borrow("KvStore")],
            return_type: t_driver_result(t_unique("KvTx")),
        },
        StdlibSignature {
            name: "kv_commit_try",
            params: vec![t_unique("KvTx")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "kv_rollback_try",
            params: vec![t_unique("KvTx")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "kv_save_snapshot_try",
            params: vec![t_borrow("KvStore"), t_borrow("FsCap"), t_simple("String")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "kv_load_snapshot_try",
            params: vec![t_borrow("FsCap"), t_simple("String")],
            return_type: t_driver_result(t_simple("KvStore")),
        },
        StdlibSignature {
            name: "queue_open_try",
            params: vec![t_simple("Int")],
            return_type: t_driver_result(t_simple("QueueCap")),
        },
        StdlibSignature {
            name: "queue_push_try",
            params: vec![t_borrow("QueueCap"), t_simple("String")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "queue_lease_try",
            params: vec![t_borrow("QueueCap")],
            return_type: t_driver_result(t_option(t_unique("QueueMsg"))),
        },
        StdlibSignature {
            name: "queue_ack_try",
            params: vec![t_unique("QueueMsg")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "queue_nack_try",
            params: vec![t_unique("QueueMsg")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "sftp_connect_try",
            params: vec![t_borrow("NetCap"), t_simple("String"), t_borrow("FsCap")],
            return_type: t_driver_result(t_simple("SftpCap")),
        },
        StdlibSignature {
            name: "sftp_put_try",
            params: vec![t_borrow("SftpCap"), t_simple("String"), t_simple("String")],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "sftp_get_try",
            params: vec![t_borrow("SftpCap"), t_simple("String")],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "sftp_list_try",
            params: vec![t_borrow("SftpCap"), t_simple("String")],
            return_type: t_driver_result(t_list(t_simple("String"))),
        },
        StdlibSignature {
            name: "email_sandbox_try",
            params: vec![
                t_borrow("NetCap"),
                t_simple("String"),
                t_list(t_simple("String")),
                t_borrow("FsCap"),
            ],
            return_type: t_driver_result(t_simple("EmailCap")),
        },
        StdlibSignature {
            name: "email_send_try",
            params: vec![
                t_borrow("EmailCap"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_driver_result(t_simple("Bool")),
        },
        // Fase 30 (v1.2.0): Zero-Training LLM Core Stdlib, RandCap/StdioCap, Prometheus v3 & Binary Media FsCap/HTTP
        StdlibSignature {
            name: "parse_int",
            params: vec![t_simple("String")],
            return_type: t_result(t_simple("Int"), t_simple("String")),
        },
        StdlibSignature {
            name: "parse_float",
            params: vec![t_simple("String")],
            return_type: t_result(t_simple("Float"), t_simple("String")),
        },
        StdlibSignature {
            name: "parse_bool",
            params: vec![t_simple("String")],
            return_type: t_result(t_simple("Bool"), t_simple("String")),
        },
        StdlibSignature {
            name: "pow",
            params: vec![t_simple("Float"), t_simple("Float")],
            return_type: t_simple("Float"),
        },
        StdlibSignature {
            name: "int_pow",
            params: vec![t_simple("Int"), t_simple("Int")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "sqrt",
            params: vec![t_simple("Float")],
            return_type: t_simple("Float"),
        },
        StdlibSignature {
            name: "floor",
            params: vec![t_simple("Float")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "ceil",
            params: vec![t_simple("Float")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "round",
            params: vec![t_simple("Float")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "float_is_nan",
            params: vec![t_simple("Float")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "float_is_finite",
            params: vec![t_simple("Float")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "str_replace",
            params: vec![t_simple("String"), t_simple("String"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "str_replace_first",
            params: vec![t_simple("String"), t_simple("String"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "str_join",
            params: vec![t_list(t_simple("String")), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "str_to_upper",
            params: vec![t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "str_to_lower",
            params: vec![t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "str_trim_start",
            params: vec![t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "str_trim_end",
            params: vec![t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "str_ends_with",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "str_last_index_of",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "str_repeat",
            params: vec![t_simple("String"), t_simple("Int")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "str_pad_start",
            params: vec![t_simple("String"), t_simple("Int"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "str_pad_end",
            params: vec![t_simple("String"), t_simple("Int"), t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "str_lines",
            params: vec![t_simple("String")],
            return_type: t_list(t_simple("String")),
        },
        StdlibSignature {
            name: "str_chars",
            params: vec![t_simple("String")],
            return_type: t_list(t_simple("String")),
        },
        StdlibSignature {
            name: "str_char_at",
            params: vec![t_simple("String"), t_simple("Int")],
            return_type: t_option(t_simple("String")),
        },
        StdlibSignature {
            name: "str_is_digits",
            params: vec![t_simple("String")],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "char_code",
            params: vec![t_simple("String")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "char_from_code",
            params: vec![t_simple("Int")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "url_encode",
            params: vec![t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "url_decode",
            params: vec![t_simple("String")],
            return_type: t_result(t_simple("String"), t_simple("String")),
        },
        StdlibSignature {
            name: "regex_match",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_result(t_simple("Bool"), t_simple("String")),
        },
        StdlibSignature {
            name: "regex_find",
            params: vec![t_simple("String"), t_simple("String")],
            return_type: t_result(t_option(t_simple("String")), t_simple("String")),
        },
        StdlibSignature {
            name: "list_range",
            params: vec![t_simple("Int"), t_simple("Int")],
            return_type: t_list(t_simple("Int")),
        },
        StdlibSignature {
            name: "rand_system",
            params: vec![],
            return_type: t_simple("RandCap"),
        },
        StdlibSignature {
            name: "rand_seeded",
            params: vec![t_simple("Int")],
            return_type: t_simple("RandCap"),
        },
        StdlibSignature {
            name: "random_int",
            params: vec![t_borrow("RandCap"), t_simple("Int"), t_simple("Int")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "random_hex",
            params: vec![t_borrow("RandCap"), t_simple("Int")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "uuid_v4",
            params: vec![t_borrow("RandCap")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "stdio_cap",
            params: vec![],
            return_type: t_simple("StdioCap"),
        },
        StdlibSignature {
            name: "stdio_read_line_opt",
            params: vec![t_borrow("StdioCap")],
            return_type: t_option(t_simple("String")),
        },
        StdlibSignature {
            name: "hex_encode",
            params: vec![t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "hex_decode_try",
            params: vec![t_simple("String")],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "base64_encode",
            params: vec![t_simple("String")],
            return_type: t_simple("String"),
        },
        StdlibSignature {
            name: "base64_decode_try",
            params: vec![t_simple("String")],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "base64_decoded_len",
            params: vec![t_simple("String")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "base64_sha256",
            params: vec![t_simple("String")],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "base64_image_mime",
            params: vec![t_simple("String")],
            return_type: t_option(t_simple("String")),
        },
        StdlibSignature {
            name: "fs_write_base64_try",
            params: vec![t_borrow("FsCap"), t_simple("String"), t_simple("String")],
            return_type: t_driver_result(t_simple("Int")),
        },
        StdlibSignature {
            name: "fs_read_base64_try",
            params: vec![t_borrow("FsCap"), t_simple("String")],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "http_respond_typed",
            params: vec![
                t_unique("HttpReply"),
                t_simple("Int"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_simple("Bool"),
        },
        StdlibSignature {
            name: "http_respond_typed_try",
            params: vec![
                t_unique("HttpReply"),
                t_simple("Int"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "http_respond_file_try",
            params: vec![
                t_unique("HttpReply"),
                t_simple("Int"),
                t_simple("String"),
                t_borrow("FsCap"),
                t_simple("String"),
            ],
            return_type: t_driver_result(t_simple("Bool")),
        },
        StdlibSignature {
            name: "http_put_json_try",
            params: vec![t_borrow("NetCap"), t_simple("String"), t_simple("String")],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "http_delete_try",
            params: vec![t_borrow("NetCap"), t_simple("String"), t_simple("String")],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "http_request_try",
            params: vec![
                t_borrow("NetCap"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
                t_simple("String"),
            ],
            return_type: t_driver_result(t_simple("String")),
        },
        StdlibSignature {
            name: "metric_inc_labeled",
            params: vec![t_simple("String"), t_simple("Map"), t_simple("Int")],
            return_type: t_simple("Int"),
        },
        StdlibSignature {
            name: "metric_gauge_set",
            params: vec![t_simple("String"), t_simple("Float")],
            return_type: t_simple("Float"),
        },
        StdlibSignature {
            name: "metric_gauge_set_labeled",
            params: vec![t_simple("String"), t_simple("Map"), t_simple("Float")],
            return_type: t_simple("Float"),
        },
        StdlibSignature {
            name: "metric_histogram_observe",
            params: vec![t_simple("String"), t_simple("Map"), t_simple("Float")],
            return_type: t_simple("Float"),
        },
    ]
}

/// Cancellation-aware dispatcher used by the Rust VMs. The legacy dispatcher
/// remains unchanged for existing primitives and external callers.
pub(crate) fn call_stdlib_with_cancellation(
    func_name: &str,
    eval_args: Vec<Value>,
    stats: &mut MemoryStats,
    limits: &VmLimits,
    cancellation: &crate::runtime::vm::concurrency::CancellationToken,
) -> Result<Value, String> {
    if matches!(
        func_name,
        "current_cancel_token"
            | "cancel_token"
            | "is_cancelled"
            | "send_cancelable"
            | "recv_cancelable"
            | "recv_timeout_cancelable"
    ) {
        return core::try_call_cancelable(func_name, eval_args, cancellation)
            .expect("cancelable channel dispatcher must handle its registered names");
    }
    call_stdlib(func_name, eval_args, stats, limits)
}

/// Despachador central de llamadas nativas compartido por `BytecodeVm` y `VirtualMachine` (IR).
/// Recibe `eval_args` por valor para preservar `Arc::strong_count == 1` en movimientos Perceus.
pub fn call_stdlib(
    func_name: &str,
    eval_args: Vec<Value>,
    stats: &mut MemoryStats,
    limits: &VmLimits,
) -> Result<Value, String> {
    if let Some(res) = core::try_call_with_limits(func_name, &eval_args, limits) {
        return res;
    }
    if let Some(res) = auth::try_call_auth(func_name, &eval_args) {
        return res;
    }
    if let Some(res) = validation::try_call_validation(func_name, &eval_args) {
        return res;
    }
    if let Some(res) = observability::try_call_observability(func_name, &eval_args) {
        return res;
    }
    if func_name.starts_with("tcp_") {
        if let Some(res) = net_raw::try_call_tcp(func_name, &eval_args) {
            return res;
        }
        return Err(format!("Unknown tcp function: {}", func_name));
    }
    if let Some(res) = caps::try_call_caps(func_name, &eval_args) {
        return res;
    }
    if func_name.starts_with("clock_")
        || func_name.starts_with("money_")
        || func_name.starts_with("i18n_")
    {
        if let Some(res) = i18n::try_call_i18n(func_name, &eval_args) {
            return res;
        }
        return Err(format!("Unknown i18n/money/clock function: {}", func_name));
    }
    if func_name.starts_with("config_") {
        if let Some(res) = config::try_call_config(func_name, &eval_args) {
            return res;
        }
        return Err(format!("Función config desconocida: {}", func_name));
    }
    if let Some(res) = security::try_call_security(func_name, &eval_args) {
        return res;
    }
    if let Some(res) = fs::try_call_fs(func_name, &eval_args, limits) {
        return res;
    }
    if let Some(res) = json_doc::try_call_json_doc(func_name, &eval_args, limits) {
        return res;
    }
    if let Some(res) = json::try_call_json(func_name, &eval_args) {
        return res;
    }
    if let Some(res) = protocols::try_call_protocols(func_name, &eval_args, limits) {
        return res;
    }
    if func_name.starts_with("mongo_") {
        if let Some(res) = mongodb::try_call_mongodb(func_name, &eval_args) {
            return res;
        }
        return Err(format!("Función mongo desconocida: {}", func_name));
    }
    if func_name.starts_with("pg_") {
        if let Some(res) = postgres::try_call_postgres(func_name, eval_args) {
            return res;
        }
        return Err(format!("Función pg desconocida: {}", func_name));
    }
    if func_name.starts_with("http_") {
        if let Some(res) = http::try_call_http(func_name, eval_args, limits) {
            return res;
        }
        return Err(format!("Función http desconocida: {}", func_name));
    }
    if func_name.starts_with("queue_") {
        if let Some(res) = queue::try_call_queue(func_name, eval_args) {
            return res;
        }
        return Err(format!("Función queue desconocida: {}", func_name));
    }
    if func_name.starts_with("kv_") {
        if let Some(res) = kv_tx::try_call_kv(func_name, eval_args) {
            return res;
        }
        return Err(format!("Función kv desconocida: {}", func_name));
    }
    if func_name.starts_with("matrix_") {
        if let Some(res) = tensor::try_call_tensor(func_name, eval_args, stats, limits) {
            return res;
        }
        return Err(format!("Función matrix desconocida: {}", func_name));
    }

    Err(format!(
        "Función no encontrada (ni usuario ni stdlib): {}",
        func_name
    ))
}
