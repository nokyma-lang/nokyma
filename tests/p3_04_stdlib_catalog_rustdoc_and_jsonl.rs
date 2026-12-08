mod common;

use common::make_temp_dir;
use nokymac::docgen::generate_api_docs;
use nokymac::frontend::{lexer, parser};
use nokymac::ir::{lower, perceus};
use nokymac::runtime::bytecode::BytecodeCompiler;
use nokymac::semantic::typecheck::TypeChecker;
use nokymac::stdlib::docs_catalog::{ALL_PRIMITIVE_DOCS, lookup_primitive_doc};
use nokymac::stdlib::json::{JsonVal, parse_json_str};
use nokymac::stdlib::{all_builtin_names, fixed_signatures};
use std::fs;
use std::path::Path;

#[test]
fn test_catalogo_stdlib_cubre_100_por_ciento_con_parametros_nombrados_y_ejemplos_compilables() {
    // 1. Toda firma fija en `stdlib::fixed_signatures()` debe tener metadatos y mismo nº de parámetros
    for sig in fixed_signatures() {
        let meta = lookup_primitive_doc(sig.name).unwrap_or_else(|| {
            panic!(
                "La primitiva '{}' no está documentada en src/stdlib/docs_catalog.rs",
                sig.name
            )
        });
        assert_eq!(
            meta.param_names.len(),
            sig.params.len(),
            "Desajuste de número de parámetros documentados en '{}'",
            sig.name
        );
        assert!(
            !meta.summary.trim().is_empty(),
            "Resumen vacío en '{}'",
            sig.name
        );
        assert!(
            !meta.example.trim().is_empty(),
            "Ejemplo vacío en '{}'",
            sig.name
        );
    }

    // 2. Toda primitiva polimórfica reservada también debe estar documentada
    for name in all_builtin_names() {
        assert!(
            lookup_primitive_doc(name).is_some(),
            "Falta documentación en docs_catalog.rs para builtin '{}'",
            name
        );
    }

    // 3. TODOS los 121 ejemplos `.nk` del catálogo deben compilar y superar TypeChecker + Perceus + Bytecode!
    for doc in ALL_PRIMITIVE_DOCS {
        let tokens = lexer::tokenize(doc.example)
            .unwrap_or_else(|(m, _)| panic!("Error léxico en ejemplo de '{}': {}", doc.name, m));
        let ast = parser::Parser::new(tokens)
            .parse_program()
            .unwrap_or_else(|e| {
                panic!(
                    "Error sintáctico en ejemplo de '{}': {}\nCódigo:\n{}",
                    doc.name, e.message, doc.example
                )
            });
        let mut checker = TypeChecker::new();
        checker.check_program(&ast).unwrap_or_else(|e| {
            panic!(
                "Error de tipos/linealidad en ejemplo de '{}': {}\nCódigo:\n{}",
                doc.name, e.message, doc.example
            )
        });
        let mut ir = lower::LoweringContext::new().lower_program(&ast);
        perceus::PerceusPass::transform_module(&mut ir);
        BytecodeCompiler::compile_module(&ir).unwrap_or_else(|e| {
            panic!(
                "Error compilando Bytecode en ejemplo de '{}': {}",
                doc.name, e
            )
        });
    }
}

#[test]
fn test_generacion_corpus_llm_llms_full_txt_y_dataset_jsonl_valido() {
    let out_dir = make_temp_dir("llm_corpus");
    let summary = generate_api_docs(Path::new("tests/fixtures"), &out_dir)
        .expect("nokymac doc debe generar corpus");

    assert!(
        summary.llm_training_pairs >= 135,
        "Se esperaban >= 135 ejemplos SFT/RAG en JSONL, generados {}",
        summary.llm_training_pairs
    );

    let llms_txt = fs::read_to_string(out_dir.join("llms.txt")).expect("llms.txt existe");
    assert!(llms_txt.contains("llms-full.txt"));
    assert!(llms_txt.contains("llm_training_examples.jsonl"));

    let llms_full =
        fs::read_to_string(out_dir.join("llms-full.txt")).expect("llms-full.txt existe");
    // Verificar que las firmas ahora muestran nombres semánticos de parámetros y ejemplos
    assert!(llms_full.contains(
        "fn pg_connect(net_cap: borrow NetCap, endpoint: String, usuario: String, password: String, base_datos: String) -> PgCap"
    ));
    assert!(llms_full.contains("demo_pg_conn"));

    let jsonl_raw = fs::read_to_string(out_dir.join("llm_training_examples.jsonl"))
        .expect("llm_training_examples.jsonl existe");
    let lines: Vec<&str> = jsonl_raw.lines().collect();
    assert_eq!(lines.len(), summary.llm_training_pairs);

    for (i, line) in lines.iter().enumerate() {
        let parsed = parse_json_str(line)
            .unwrap_or_else(|e| panic!("Línea JSONL #{} no es JSON RFC 8259 válido: {}", i + 1, e));
        if let JsonVal::Obj(obj) = parsed {
            assert!(obj.contains_key("instruction"));
            assert!(obj.contains_key("code"));
            assert!(obj.contains_key("signature"));
            assert!(obj.contains_key("symbol"));
        } else {
            panic!("Línea JSONL #{} no es objeto JSON", i + 1);
        }
    }

    let _ = fs::remove_dir_all(&out_dir);
}
