use crate::frontend::ast::{Block, FnDecl, Program, Spanned, TopLevelDecl};
use crate::frontend::loader::load_program_from_file;
use crate::frontend::{lexer, parser};
use crate::ir::{lower, perceus};
use crate::runtime::bytecode::BytecodeCompiler;
use crate::semantic::typecheck::TypeChecker;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ExtractedDoctest {
    pub symbol_name: String,
    pub code: String,
}

/// Extrae todos los bloques de ejemplo ```` ```nokyma ... ``` ```` presentes en comentarios `///`
/// de las declaraciones de un módulo `.nk`.
pub fn extract_doctests_from_program(prog: &Program) -> Vec<ExtractedDoctest> {
    let mut out = Vec::new();
    for decl in &prog.declarations {
        match &decl.node {
            TopLevelDecl::Struct(s) => collect_fenced(&s.name, &s.docs, &mut out),
            TopLevelDecl::Type(t) => collect_fenced(&t.name, &t.docs, &mut out),
            TopLevelDecl::Interface(i) => {
                collect_fenced(&i.name, &i.docs, &mut out);
                for m in &i.methods {
                    collect_fenced(&format!("{}::{}", i.name, m.name), &m.docs, &mut out);
                }
            }
            TopLevelDecl::Impl(imp) => {
                collect_fenced(&imp.target_type, &imp.docs, &mut out);
                for m in &imp.methods {
                    collect_fenced(
                        &format!("{}::{}", imp.target_type, m.name),
                        &m.docs,
                        &mut out,
                    );
                }
            }
            TopLevelDecl::Fn(f) => collect_fenced(&f.name, &f.docs, &mut out),
            TopLevelDecl::Task(t) => collect_fenced(&t.name, &t.docs, &mut out),
            TopLevelDecl::Test(t) => collect_fenced(&t.name, &t.docs, &mut out),
            TopLevelDecl::Import(_) => {}
        }
    }
    out
}

fn collect_fenced(symbol: &str, docs: &[String], out: &mut Vec<ExtractedDoctest>) {
    let mut in_block = false;
    let mut buf = Vec::new();

    for line in docs {
        let trimmed = line.trim();
        if !in_block {
            if trimmed == "```nokyma" || trimmed == "```nk" {
                in_block = true;
                buf.clear();
            }
        } else if trimmed == "```" {
            in_block = false;
            let joined = buf.join("\n");
            if !joined.trim().is_empty() {
                out.push(ExtractedDoctest {
                    symbol_name: symbol.to_string(),
                    code: joined,
                });
            }
            buf.clear();
        } else {
            buf.push(line.clone());
        }
    }
}

fn looks_like_top_level_snippet(code: &str) -> bool {
    for line in code.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with("//") {
            continue;
        }
        return t.starts_with("fn ")
            || t.starts_with("task ")
            || t.starts_with("struct ")
            || t.starts_with("type ")
            || t.starts_with("interface ")
            || t.starts_with("impl ")
            || t.starts_with("import ");
    }
    false
}

/// Compila y verifica estáticamente (Lexer + Parser + TypeChecker + Linealidad + Perceus + Bytecode)
/// todos los ejemplos ```` ```nokyma ```` documentados en `///` dentro de `file_path`.
pub fn verify_file_doctests(file_path: &Path, single_prog: &Program) -> Result<usize, String> {
    let doctests = extract_doctests_from_program(single_prog);
    if doctests.is_empty() {
        return Ok(0);
    }

    // Cargar el programa completo con sus `import` resueltos como contexto base para los ejemplos
    let (base_prog, _) = load_program_from_file(file_path).map_err(|e| {
        format!(
            "Error resolviendo contexto para doctests en '{}': {}",
            file_path.display(),
            e.message
        )
    })?;

    for (idx, dt) in doctests.iter().enumerate() {
        let snippet_src = if looks_like_top_level_snippet(&dt.code) {
            dt.code.clone()
        } else {
            format!("fn __nokyma_doctest_{}() {{\n{}\n}}", idx, dt.code)
        };

        let tokens = lexer::tokenize(&snippet_src).map_err(|(m, _)| {
            format!(
                "Doctest inválido en '{}' (símbolo `{}`): error léxico: {}",
                file_path.display(),
                dt.symbol_name,
                m
            )
        })?;
        let snippet_prog = parser::Parser::new(tokens).parse_program().map_err(|e| {
            format!(
                "Doctest inválido en '{}' (símbolo `{}`): error sintáctico: {}",
                file_path.display(),
                dt.symbol_name,
                e.message
            )
        })?;

        let snippet_defines_main = snippet_prog
            .declarations
            .iter()
            .any(|d| matches!(&d.node, TopLevelDecl::Fn(f) if f.name == "main"));

        let mut merged_decls: Vec<Spanned<TopLevelDecl>> = base_prog
            .declarations
            .iter()
            .filter(|d| {
                !(snippet_defines_main
                    && matches!(&d.node, TopLevelDecl::Fn(f) if f.name == "main"))
            })
            .cloned()
            .collect();

        for d in snippet_prog.declarations {
            if !matches!(&d.node, TopLevelDecl::Import(_)) {
                merged_decls.push(d);
            }
        }

        let combined = Program {
            declarations: merged_decls,
        };

        let mut checker = TypeChecker::new();
        checker.check_program(&combined).map_err(|e| {
            format!(
                "Doctest falló verificación de tipos/linealidad en '{}' (símbolo `{}`): {}",
                file_path.display(),
                dt.symbol_name,
                e.message
            )
        })?;

        let mut lowerer = lower::LoweringContext::new();
        let mut ir = lowerer.lower_program(&combined);
        perceus::PerceusPass::transform_module(&mut ir);
        BytecodeCompiler::compile_module(&ir).map_err(|e| {
            format!(
                "Doctest falló compilación Bytecode en '{}' (símbolo `{}`): {}",
                file_path.display(),
                dt.symbol_name,
                e
            )
        })?;
    }

    let _ = Block { statements: vec![] };
    let _ = FnDecl {
        docs: vec![],
        name: String::new(),
        generics: vec![],
        generic_bounds: vec![],
        params: vec![],
        return_type: None,
        contracts: vec![],
        body: Block { statements: vec![] },
    };

    Ok(doctests.len())
}
