use nokyma_json::escape_json_str;
use nokymac::diagnostics::Diagnostic;
use nokymac::i18n::Lang;
use nokymac::lsp::serve_io;
use std::io::Cursor;

fn frame(json: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{}", json.len(), json)
}

#[test]
fn p15_03_lsp_multifile_imports_crossfile_definition_hover_and_quickfix() {
    let dir = std::env::temp_dir().join(format!("nokyma_p15_03_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let lib_path = dir.join("math_lib.nk");
    let main_path = dir.join("main.nk");
    let lib_uri = format!("file://{}", lib_path.display());
    let main_uri = format!("file://{}", main_path.display());

    let lib_src = "/// Triples an integer.\nfn triple(x: Int) -> Int {\n    return x * 3\n}\n";
    let main_src = "import \"math_lib.nk\"\nfn main() -> Int {\n    return triple(14)\n}\n";

    // Also test a file with an immutable reassignment to verify machine-applicable WorkspaceEdit
    let fix_path = dir.join("fixme.nk");
    let fix_uri = format!("file://{}", fix_path.display());
    let fix_src =
        "fn main() -> Int {\n    let counter = 1\n    counter = 2\n    return counter\n}\n";

    let mut input = String::new();
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
    ));
    // Open lib_uri ONLY in memory (never written to disk!) to prove overlay works
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":{},"languageId":"nokyma","version":1,"text":{}}}}}}}"#,
        escape_json_str(&lib_uri),
        escape_json_str(lib_src)
    )));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":{},"languageId":"nokyma","version":1,"text":{}}}}}}}"#,
        escape_json_str(&main_uri),
        escape_json_str(main_src)
    )));
    // Cross-file hover on `triple` (line 2, col 12)
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{{"textDocument":{{"uri":{}}},"position":{{"line":2,"character":12}}}}}}"#,
        escape_json_str(&main_uri)
    )));
    // Cross-file go-to-definition on `triple` (line 2, col 12)
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"textDocument/definition","params":{{"textDocument":{{"uri":{}}},"position":{{"line":2,"character":12}}}}}}"#,
        escape_json_str(&main_uri)
    )));
    // Open fixme.nk and request codeAction quick-fix
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":{},"languageId":"nokyma","version":1,"text":{}}}}}}}"#,
        escape_json_str(&fix_uri),
        escape_json_str(fix_src)
    )));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","id":4,"method":"textDocument/codeAction","params":{{"textDocument":{{"uri":{}}},"context":{{"diagnostics":[]}}}}}}"#,
        escape_json_str(&fix_uri)
    )));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":5,"method":"shutdown","params":null}"#,
    ));
    input.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

    let mut out_buf = Vec::new();
    serve_io(Cursor::new(input.as_bytes()), &mut out_buf, Lang::En).expect("lsp serve_io ok");
    let out = String::from_utf8(out_buf).unwrap();

    // 1. main.nk importing in-memory math_lib.nk must have ZERO diagnostics
    let expected_clean = format!(r#""uri":{},"diagnostics":[]"#, escape_json_str(&main_uri));
    assert!(
        out.contains(&expected_clean),
        "main.nk should have 0 diagnostics with in-memory import, got:\n{}",
        out
    );

    // 2. Cross-file hover returns signature + doc comment from math_lib.nk
    assert!(
        out.contains("fn triple(x: Int) -> Int"),
        "missing cross-file hover"
    );
    assert!(
        out.contains("Triples an integer."),
        "missing cross-file doc"
    );

    // 3. Cross-file definition jumps to math_lib.nk URI
    assert!(
        out.contains(&format!(
            r#""id":3,"result":{{"uri":{}"#,
            escape_json_str(&lib_uri)
        )),
        "cross-file definition should point to math_lib.nk, got:\n{}",
        out
    );

    // 4. codeAction returns machine-applicable WorkspaceEdit inserting `mut `
    assert!(
        out.contains(r#""newText":"mut ""#),
        "expected machine-applicable WorkspaceEdit quickfix, got:\n{}",
        out
    );

    // 5. Diagnostic::to_json() emits structured suggested_fix
    let diag = Diagnostic::error_localized(
        "typecheck",
        "fixme.nk",
        Some("NK1205"),
        &["counter".into()],
        "No se puede reasignar la variable inmutable 'counter'".into(),
        None,
        Lang::En,
        Some(fix_src),
        Some(&(39..50)),
    );
    let json = diag.to_json();
    assert!(
        json.contains(r#""suggested_fix":{"span":[27,27],"replacement":"mut ","title":"#)
            && json.contains(r#""applicability":"machine_applicable""#),
        "expected structured suggested_fix in JSON, got: {}",
        json
    );

    let _ = std::fs::remove_dir_all(&dir);
}
