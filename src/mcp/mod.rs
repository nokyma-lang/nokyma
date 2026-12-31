//! Servidor nativo **Model Context Protocol (MCP)** sobre JSON-RPC 2.0 `stdio` e inspector semántico AI-First.
//!
//! Expone a cualquier host de agentes (Claude, Gemini, Cursor, orquestadores propios) cuatro herramientas
//! deterministas: `nokyma_check`, `nokyma_inspect`, `nokyma_run` (con cuotas `VmLimits` obligatorias) y `nokyma_disasm`.
//!
//! ## Ejemplo: Invocar una Petición JSON-RPC 2.0 MCP en Memoria
//!
//! ```rust
//! use nokymac::mcp::handle_mcp_request_line;
//!
//! let req = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#;
//! let resp = handle_mcp_request_line(req).expect("respuesta JSON-RPC");
//! assert!(resp.contains("nokyma_check"));
//! assert!(resp.contains("nokyma_inspect"));
//! ```

pub mod ast_patch;
pub mod ast_v3;
pub mod codegen;
pub mod executor;
pub mod http_server;
pub mod impact;
pub mod importer;
pub mod introspect;
pub mod protocol;
pub mod server;

pub use ast_patch::{
    StructuralPatchReport, VerifyReport, apply_structural_ops_file, apply_structural_ops_source,
    emit_canonical_ast_json_file, emit_canonical_ast_json_file_with_options,
    emit_canonical_ast_json_from_source, emit_canonical_ast_json_with_options,
    program_to_canonical_json, verify_file,
};
pub use ast_v3::{reconstruct_source_from_ast_json, reconstruct_source_from_ast_json_file};

pub use codegen::{
    ExportedToolSpec, discover_exported_tools, dispatch_module_mcp_jsonrpc,
    generate_agent_card_from_file, generate_agent_card_from_program, generate_mcp_wrapper_nk,
    run_module_mcp_stdio,
};
pub use executor::{
    ExecutionPermissionManifest, ExecutorConfig, build_permission_manifest,
    dispatch_executor_jsonrpc, run_executor_stdio,
};
pub use http_server::{
    HttpMcpConfig, build_signed_agent_card, normalize_bind_addr, run_module_mcp_http,
};
pub use impact::{
    AtomicEditReport, AtomicEditSpec, ImpactReport, analyze_symbol_impact, apply_atomic_edit,
};
pub use importer::{
    ImportedTool, McpImportOptions, fetch_tools_from_source, generate_nokyma_module,
    parse_tools_from_json,
};
pub use introspect::{ModuleManifest, inspect_program};
pub use protocol::{
    MCP_LATEST_PROTOCOL_VERSION, MCP_SUPPORTED_PROTOCOL_VERSIONS, McpServerInfo, McpToolBackend,
    dispatch_mcp_jsonrpc_line, negotiate_protocol_version,
};
pub use server::{handle_mcp_request_line, run_stdio_server};
