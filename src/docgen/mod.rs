//! Motor de autogeneración documental (`nokymac doc`) para humanos y entrenamiento/RAG de LLMs.
//!
//! A partir del AST verificado y el catálogo semántico de `stdlib`, produce en una sola pasada:
//! - `index.html`: portal interactivo listo para GitHub Pages.
//! - `openapi.json`: especificación OpenAPI 3.1.0 con `components.schemas` reales.
//! - `stdlib_reference.md` y `modules_reference.md`: referencias Markdown con ejemplos compilados.
//! - `llms.txt`, `llms-full.txt` y `llm_training_examples.jsonl`: artefactos listos para ingesta directa y *fine-tuning* de modelos LLM.

pub mod doctest;
pub mod html;
pub mod llm_corpus;
pub mod openapi;
pub mod stdlib_doc;

use crate::frontend::{lexer, parser};
use crate::mcp::introspect::{ModuleManifest, inspect_program};
use doctest::verify_file_doctests;
use llm_corpus::{render_llms_full_txt, render_llms_txt, render_training_jsonl};
use openapi::{
    RestEndpointDoc, collect_structs_from_program, collect_types_from_program,
    extract_endpoints_from_program, render_openapi_json_with_types,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use stdlib_doc::{collect_stdlib_categories, render_stdlib_markdown};

/// Resumen cuantitativo devuelto tras ejecutar `generate_api_docs`.
#[derive(Debug)]
pub struct DocGenSummary {
    pub out_dir: PathBuf,
    pub modules_documented: usize,
    pub endpoints_discovered: usize,
    pub stdlib_primitives: usize,
    pub doctests_verified: usize,
    pub llm_training_pairs: usize,
}

fn collect_nk_files_sorted(target: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if target.is_file() {
        if target.extension().and_then(|e| e.to_str()) == Some("nk") {
            out.push(target.to_path_buf());
        }
        return Ok(());
    }
    let entries = fs::read_dir(target)
        .map_err(|e| format!("nokymac doc: no se pudo leer '{}': {}", target.display(), e))?;
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|d| d.path())).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            collect_nk_files_sorted(&p, out)?;
        } else if p.extension().and_then(|e| e.to_str()) == Some("nk") {
            out.push(p);
        }
    }
    Ok(())
}

fn render_modules_markdown(manifests: &[ModuleManifest], endpoints: &[RestEndpointDoc]) -> String {
    let mut md = String::new();
    md.push_str("# Contratos de Módulos Nokyma (`.nk`), Documentación `///` y API REST\n\n");
    md.push_str("> Generado automáticamente por `nokymac doc` verificando mediante compilación todos los bloques de ejemplo ```` ```nokyma ````.\n\n");

    if !endpoints.is_empty() {
        md.push_str("## 1. Superficie HTTP/1.1 REST (PetShop CQRS + Outbox)\n\n");
        md.push_str("| Método | Ruta | Seguridad | Códigos HTTP | Handler |\n| :--- | :--- | :--- | :--- | :--- |\n");
        for ep in endpoints {
            let sec = if ep.requires_auth {
                "`X-Nokyma-Token` (HMAC)"
            } else {
                "Público (Lectura CQRS / Health)"
            };
            let codes: Vec<String> = ep.status_codes.iter().map(|c| format!("`{}`", c)).collect();
            md.push_str(&format!(
                "| **`{}`** | `{}` | {} | {} | `{}` (`{}`) |\n",
                ep.method,
                ep.path,
                sec,
                codes.join(", "),
                ep.handler_fn,
                ep.source_file
            ));
        }
        md.push('\n');
    }

    md.push_str("## 2. Manifiestos Semánticos y Ejemplos Compilados por Módulo\n\n");
    for m in manifests {
        let profile = if m.pure_computation {
            "`PURE_COMPUTATION` (cero capacidades de E/S)"
        } else {
            "`CAPABILITY_GATED`"
        };
        md.push_str(&format!("### `{}` — {}\n\n", m.file, profile));
        if !m.capabilities_required.is_empty() || !m.capabilities_minted.is_empty() {
            md.push_str(&format!(
                "- **Capacidades requeridas en firmas:** `{}`\n- **Capacidades instanciadas:** `{}`\n\n",
                if m.capabilities_required.is_empty() {
                    "ninguna".into()
                } else {
                    m.capabilities_required.join(", ")
                },
                if m.capabilities_minted.is_empty() {
                    "ninguna".into()
                } else {
                    m.capabilities_minted.join(", ")
                }
            ));
        }
        md.push_str("```nokyma\n");
        md.push_str(&m.to_compact_text_with_docs());
        md.push_str("```\n\n");
    }

    md
}

fn render_index_readme(summary: &DocGenSummary) -> String {
    format!(
        "# Documentación de API y Corpus de Entrenamiento LLM (`nokymac doc`)\n\n\
Esta carpeta es generada de forma determinista por el propio compilador **`nokymac doc`** y publicada automáticamente mediante GitHub Actions.\n\n\
## Artefactos para Humanos\n\n\
- [`index.html`](index.html) — Portal interactivo HTML (GitHub Pages) con buscador en tiempo real, parámetros nombrados y ejemplos `.nk`.\n\
- [`openapi.json`](openapi.json) — Especificación **OpenAPI 3.1.0** con `components.schemas` tipados autodescubiertos desde el AST ({} endpoints).\n\
- [`stdlib_reference.md`](stdlib_reference.md) — Referencia completa de las {} primitivas de la librería estándar con descripción y ejemplo compilado.\n\
- [`modules_reference.md`](modules_reference.md) — Manifiestos de contratos Liskov, comentarios `///` y {} doctests compilados en {} módulos `.nk`.\n\n\
## Artefactos AI-Ready (Entrenamiento SFT & Contexto RAG para LLMs)\n\n\
- [`llms.txt`](llms.txt) — Índice estándar `llms.txt` para descubrimiento por agentes.\n\
- [`llms-full.txt`](llms-full.txt) — Contexto autocontenido de un solo archivo con gramática, reglas Perceus y todos los ejemplos.\n\
- [`llm_training_examples.jsonl`](llm_training_examples.jsonl) — Dataset JSON Lines con **{} ejemplos verificados por el compilador** listos para *fine-tuning* o RAG.\n\n\
## Regeneración Local\n\n\
```bash\n\
cargo run -- doc --out docs/api std\n\
```\n",
        summary.endpoints_discovered,
        summary.stdlib_primitives,
        summary.doctests_verified,
        summary.modules_documented,
        summary.llm_training_pairs
    )
}

/// Audita los archivos `.nk` en `target_path`, verifica sus doctests y escribe todos los artefactos en `out_dir`.
pub fn generate_api_docs(target_path: &Path, out_dir: &Path) -> Result<DocGenSummary, String> {
    let mut nk_files = Vec::new();
    collect_nk_files_sorted(target_path, &mut nk_files)?;

    let mut manifests = Vec::with_capacity(nk_files.len());
    let mut module_sources = Vec::with_capacity(nk_files.len());
    let mut endpoints = Vec::new();
    let mut known_structs = BTreeMap::new();
    let mut known_types = BTreeMap::new();
    let mut doctests_verified = 0usize;

    for file in &nk_files {
        let display_name = file.to_string_lossy().replace('\\', "/");
        let source = fs::read_to_string(file)
            .map_err(|e| format!("nokymac doc: error leyendo '{}': {}", display_name, e))?;
        let tokens = lexer::tokenize(&source).map_err(|(msg, _)| {
            format!("nokymac doc: error léxico en '{}': {}", display_name, msg)
        })?;
        let prog = parser::Parser::new(tokens).parse_program().map_err(|e| {
            format!(
                "nokymac doc: error sintáctico en '{}': {}",
                display_name, e.message
            )
        })?;

        doctests_verified += verify_file_doctests(file, &prog)?;
        collect_structs_from_program(&prog, &mut known_structs);
        collect_types_from_program(&prog, &mut known_types);
        endpoints.extend(extract_endpoints_from_program(&display_name, &prog));
        let manifest = inspect_program(&display_name, &prog);
        module_sources.push((manifest.clone(), source));
        manifests.push(manifest);
    }

    let categories = collect_stdlib_categories();
    let stdlib_primitives: usize = categories.iter().map(|c| c.functions.len()).sum();

    fs::create_dir_all(out_dir).map_err(|e| {
        format!(
            "nokymac doc: no se pudo crear '{}': {}",
            out_dir.display(),
            e
        )
    })?;

    let stdlib_md = render_stdlib_markdown();
    let modules_md = render_modules_markdown(&manifests, &endpoints);
    let openapi_json = render_openapi_json_with_types(&endpoints, &known_structs, &known_types);
    let portal_html = html::render_portal_html(&manifests, &endpoints, &categories);
    let llms_full_txt = render_llms_full_txt(&categories, &manifests, &endpoints);
    let (training_jsonl, llm_training_pairs) = render_training_jsonl(&categories, &module_sources);
    let llms_txt = render_llms_txt(
        manifests.len(),
        stdlib_primitives,
        endpoints.len(),
        llm_training_pairs,
    );

    let summary = DocGenSummary {
        out_dir: out_dir.to_path_buf(),
        modules_documented: manifests.len(),
        endpoints_discovered: endpoints.len(),
        stdlib_primitives,
        doctests_verified,
        llm_training_pairs,
    };
    let readme_md = render_index_readme(&summary);

    fs::write(out_dir.join("stdlib_reference.md"), stdlib_md)
        .map_err(|e| format!("Error escribiendo stdlib_reference.md: {}", e))?;
    fs::write(out_dir.join("modules_reference.md"), modules_md)
        .map_err(|e| format!("Error escribiendo modules_reference.md: {}", e))?;
    fs::write(out_dir.join("openapi.json"), openapi_json)
        .map_err(|e| format!("Error escribiendo openapi.json: {}", e))?;
    fs::write(out_dir.join("index.html"), portal_html)
        .map_err(|e| format!("Error escribiendo index.html: {}", e))?;
    fs::write(
        out_dir.join("logo.jpeg"),
        include_bytes!("../../assets/logo.jpeg"),
    )
    .map_err(|e| format!("Error escribiendo logo.jpeg: {}", e))?;
    fs::write(out_dir.join("llms.txt"), llms_txt)
        .map_err(|e| format!("Error escribiendo llms.txt: {}", e))?;
    fs::write(out_dir.join("llms-full.txt"), llms_full_txt)
        .map_err(|e| format!("Error escribiendo llms-full.txt: {}", e))?;
    fs::write(out_dir.join("llm_training_examples.jsonl"), training_jsonl)
        .map_err(|e| format!("Error escribiendo llm_training_examples.jsonl: {}", e))?;
    fs::write(out_dir.join("README.md"), readme_md)
        .map_err(|e| format!("Error escribiendo README.md: {}", e))?;

    Ok(summary)
}
