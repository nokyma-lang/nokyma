use nokymac::i18n::Lang;
use nokymac::lsp::serve_io;
use std::io::Cursor;

fn frame(json: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{}", json.len(), json)
}

#[test]
fn test_lsp_initialize_diagnostics_hover_definition_formatting_and_code_action() {
    let uri = "file:///tests/fixtures/sample.nk";
    let broken_src = "fn main() -> Int {\n    return \"not_an_int\"\n}\n";
    let valid_src = "/// Doubles a positive integer.\nfn double(x: Int) -> Int\n    requires x > 0\n    ensures result == x * 2\n{\n    return x * 2\n}\n\nfn main() -> Int {\n    return double(21)\n}\n";

    let mut input = String::new();
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
    ));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#,
    ));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{}","languageId":"nokyma","version":1,"text":{}}}}}}}"#,
        uri,
        nokyma_json::escape_json_str(broken_src)
    )));
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{}","version":2}},"contentChanges":[{{"text":{}}}]}}}}"#,
        uri,
        nokyma_json::escape_json_str(valid_src)
    )));
    // Hover over `double` on line 9 (`    return double(21)` -> line 9, char 12)
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{{"textDocument":{{"uri":"{}"}},"position":{{"line":9,"character":12}}}}}}"#,
        uri
    )));
    // Go-to-definition for `double` on line 9, char 12
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"textDocument/definition","params":{{"textDocument":{{"uri":"{}"}},"position":{{"line":9,"character":12}}}}}}"#,
        uri
    )));
    // Formatting
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","id":4,"method":"textDocument/formatting","params":{{"textDocument":{{"uri":"{}"}}}}}}"#,
        uri
    )));
    // CodeAction for NK1201
    input.push_str(&frame(&format!(
        r#"{{"jsonrpc":"2.0","id":5,"method":"textDocument/codeAction","params":{{"textDocument":{{"uri":"{}"}},"context":{{"diagnostics":[{{"code":"NK1201"}}]}}}}}}"#,
        uri
    )));
    input.push_str(&frame(
        r#"{"jsonrpc":"2.0","id":6,"method":"shutdown","params":null}"#,
    ));
    input.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

    let mut output = Vec::new();
    serve_io(Cursor::new(input.into_bytes()), &mut output, Lang::En)
        .expect("LSP session must succeed");

    let out_str = String::from_utf8(output).expect("valid UTF-8 LSP stream");
    assert!(out_str.contains("\"hoverProvider\":true"));
    assert!(out_str.contains("\"documentFormattingProvider\":true"));
    assert!(out_str.contains("textDocument/publishDiagnostics"));
    assert!(out_str.contains("\"diagnostics\":[]"));
    assert!(out_str.contains("Doubles a positive integer."));
    assert!(out_str.contains("Requires:"));
    assert!(out_str.contains("\"id\":3,\"result\":{\"uri\":\"file:///tests/fixtures/sample.nk\""));
    assert!(out_str.contains("\"id\":4,\"result\":[{\"range\""));
    assert!(out_str.contains("Explain NK1201"));
}
