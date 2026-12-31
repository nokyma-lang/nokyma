//! Generador de artefactos nativos de contexto y entrenamiento para LLMs (`llms.txt`, `llms-full.txt` y `llm_training_examples.jsonl`).

use super::openapi::RestEndpointDoc;
use super::stdlib_doc::StdlibCategory;
use crate::mcp::introspect::ModuleManifest;
use crate::stdlib::json::escape_json_str;

/// Generates the standard `llms.txt` index (English-first) for LLM agents and crawlers.
pub fn render_llms_txt(
    modules_count: usize,
    primitives_count: usize,
    endpoints_count: usize,
    jsonl_examples_count: usize,
) -> String {
    format!(
        "# Nokyma (nokymac) — AI-First Systems Language, Native AOT Compiler & Global i18n Runtime\n\n\
> AI-First programming language built for deterministic LLM code generation and human auditability: Perceus linear memory (zero GC, zero manual lifetimes), Liskov interface contracts (`requires`/`ensures`/`where`), Zero-Trust object capabilities (`FsCap`, `NetCap`, `EnvCap`, `ConfigCap`, `ClockCap`, `PgCap`, `MongoCap`), exact ISO 4217 `Money` & CLDR i18n, Native AOT C11 (-O3 SIMD), Ed25519 signed package policy, interactive Playground, and native MCP server.\n\n\
## Auto-Generated Context & Training Artifacts\n\n\
- [llms-full.txt](llms-full.txt): Complete single-file LLM context (language invariants + {primitives_count} stdlib primitives with compiler-verified examples + {modules_count} module manifests).\n\
- [llm_training_examples.jsonl](llm_training_examples.jsonl): SFT / Few-Shot RAG corpus with {jsonl_examples_count} compiler-verified examples (English & Spanish).\n\
- [openapi.json](openapi.json): OpenAPI 3.1.0 specification with typed `components.schemas` ({endpoints_count} REST endpoints).\n\
- [stdlib_reference.md](stdlib_reference.md): Detailed standard library reference with named parameters and `.nk` examples.\n\
- [modules_reference.md](modules_reference.md): Contracts, refined types, and capability profiles of reference modules.\n"
    )
}

/// Generates `llms-full.txt` consolidating syntax invariants, Perceus semantics, stdlib catalog, and module contracts.
pub fn render_llms_full_txt(
    categories: &[StdlibCategory],
    manifests: &[ModuleManifest],
    endpoints: &[RestEndpointDoc],
) -> String {
    let mut out = String::with_capacity(65536);
    out.push_str("# NOKYMA (nokymac) — COMPLETE LLM REFERENCE & VERIFIED CODEBOOK\n\n");
    out.push_str("## 1. Invariant Rules for Error-Free Nokyma (.nk) Code Generation\n");
    out.push_str("1. ZERO semicolons (`;`): statements are separated by newlines; booleans use `and`/`or`/`not` (never `&&`/`||`/`!`); strings use double quotes `\"...\"` only (never `'...'`).\n");
    out.push_str("2. Immutable by default (`let x = 1`); use `let mut` for reassignment or `.push(...)`, `s = s with { field: val }` for immutable struct updates (never `s.field = val`), and `let _ = expr` only for non-unique values (`NK1203` forbids discarding `unique` handles).\n");
    out.push_str("3. Flat imports & refined types: `import \"mod.nk\"` brings `Type`/`fn` directly into scope (never `mod::Type` or `mod::fn(...)`; use `::` only for ADT variants `Type::Variant(...)`). Refined types bind `value`: `type PositivePrice = Float where value > 0.0`.\n");
    out.push_str("4. Perceus linear handles (`unique PgTx`, `unique KvTx`, `unique HttpReply`, `unique QueueMsg`, `unique Matrix`): early `return` without `commit`/`respond`/`ack` triggers `PERCEUS_DROP` for automatic SQL/KV `ROLLBACK`, HTTP 500, or requeue.\n");
    out.push_str("5. Typed HTTP/JSON replies: always use `reply |> http_json(status, MyStruct { ... })` (never hand-escaped JSON strings).\n");
    out.push_str("6. Multi-stage CI/CD config & root capabilities: receive `EnvCap`/`NetCap`/`FsCap`/`ConfigCap` as `fn main(...)` parameters (never ambient constructors).\n");
    out.push_str("7. Global i18n & exact money: never use `Float` for currency arithmetic; use `money_parse`/`money_mul`/`money_convert`/`money_format`, `ClockCap` (`clock_fixed` in tests), `i18n_format_date`, `i18n_format_message`, and `i18n_negotiate_lang`.\n");
    out.push_str("8. Deterministic diagnostics & 0-turn autofix: run `nokymac --lang <en|es> check --json --fix <file.nk>` or `nokymac explain <NKxxxx>`.\n\n");

    out.push_str(
        "## 2. Complete Stdlib Primitives Catalog (Named Signatures + Verified Examples)\n\n",
    );
    for cat in categories {
        out.push_str(&format!("### {}\n{}\n\n", cat.title, cat.description));
        for f in &cat.functions {
            out.push_str(&format!("#### `{}`\n", f.signature));
            out.push_str(&format!("- **Memoria/Propiedad:** {}\n", f.linear_note));
            out.push_str(&format!("- **Comportamiento:** {}\n", f.summary));
            out.push_str("```nokyma\n");
            out.push_str(f.example);
            out.push_str("\n```\n\n");
        }
    }

    if !endpoints.is_empty() {
        out.push_str("## 3. Rutas HTTP/1.1 REST Autodescubiertas\n\n");
        for ep in endpoints {
            out.push_str(&format!(
                "- `{} {}` -> códigos `{:?}`, auth_hmac=`{}` (`{}`)\n",
                ep.method, ep.path, ep.status_codes, ep.requires_auth, ep.source_file
            ));
        }
        out.push('\n');
    }

    out.push_str("## 4. Manifiestos de Módulos de Referencia (.nk)\n\n");
    for m in manifests {
        out.push_str(&format!(
            "### {}\n```nokyma\n{}```\n\n",
            m.file,
            m.to_compact_text_with_docs()
        ));
    }

    out
}

/// Genera `llm_training_examples.jsonl` (un objeto JSON RFC 8259 por línea) listo para fine-tuning SFT o indexación vectorial RAG.
pub fn render_training_jsonl(
    categories: &[StdlibCategory],
    module_sources: &[(ModuleManifest, String)],
) -> (String, usize) {
    let mut lines = Vec::new();

    for cat in categories {
        for f in &cat.functions {
            let prompt = format!(
                "Escribe código válido en Nokyma (.nk) que demuestre el uso correcto de `{}`. {}",
                f.signature, f.summary
            );
            let row = format!(
                "{{\"category\":{},\"code\":{},\"instruction\":{},\"kind\":\"stdlib_primitive\",\"linear_semantics\":{},\"signature\":{},\"symbol\":{}}}",
                escape_json_str(cat.title),
                escape_json_str(f.example),
                escape_json_str(&prompt),
                escape_json_str(f.linear_note),
                escape_json_str(&f.signature),
                escape_json_str(&f.name)
            );
            lines.push(row);
        }
    }

    for (manifest, full_code) in module_sources {
        let caps_joined = if manifest.pure_computation {
            "PURE_COMPUTATION".to_string()
        } else {
            format!(
                "required=[{}], minted=[{}]",
                manifest.capabilities_required.join(", "),
                manifest.capabilities_minted.join(", ")
            )
        };
        let prompt = format!(
            "Implementa en Nokyma (.nk) el módulo `{}` cumpliendo el perfil de seguridad `{}` y su contrato:\n{}",
            manifest.file,
            caps_joined,
            manifest.to_compact_text()
        );
        let row = format!(
            "{{\"category\":\"verified_reference_module\",\"code\":{},\"instruction\":{},\"kind\":\"full_module\",\"linear_semantics\":{},\"signature\":{},\"symbol\":{}}}",
            escape_json_str(full_code.trim()),
            escape_json_str(&prompt),
            escape_json_str(&caps_joined),
            escape_json_str(manifest.to_compact_text().trim()),
            escape_json_str(&manifest.file)
        );
        lines.push(row);
    }

    let count = lines.len();
    let mut joined = lines.join("\n");
    joined.push('\n');
    (joined, count)
}
