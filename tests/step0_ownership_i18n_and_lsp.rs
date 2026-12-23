use nokymac::i18n::{Lang, classify_static_error, help, render};
use nokymac::lsp;
use std::io::{BufRead, BufReader, Cursor, Read, Write};

fn send_lsp_messages(messages: &[String]) -> String {
    let mut input = Vec::new();
    for msg in messages {
        write!(input, "Content-Length: {}\r\n\r\n{}", msg.len(), msg).unwrap();
    }
    let mut output = Vec::new();
    lsp::serve_io(Cursor::new(input), &mut output, Lang::En).unwrap();
    String::from_utf8(output).unwrap()
}

fn parse_lsp_frames(raw: &str) -> Vec<String> {
    let mut frames = Vec::new();
    let mut reader = BufReader::new(Cursor::new(raw.as_bytes()));
    loop {
        let mut content_len = None;
        let mut line = String::new();
        let n = reader.read_line(&mut line).unwrap();
        if n == 0 {
            break;
        }
        while !line.trim().is_empty() {
            if let Some(rest) = line.strip_prefix("Content-Length:") {
                content_len = rest.trim().parse::<usize>().ok();
            }
            line.clear();
            if reader.read_line(&mut line).unwrap() == 0 {
                break;
            }
        }
        if let Some(len) = content_len {
            let mut body = vec![0u8; len];
            reader.read_exact(&mut body).unwrap();
            frames.push(String::from_utf8(body).unwrap());
        }
    }
    frames
}

#[test]
fn test_all_ownership_and_linearity_errors_are_classified_and_localized() {
    let cases: &[(&str, &str)] = &[
        (
            "Error de ownership: no se puede mover un campo o índice desde el préstamo 't'.",
            "NK1208",
        ),
        (
            "Error de ownership: el closure no puede capturar la referencia prestada ('borrow') 't' porque puede escapar de su ámbito.",
            "NK1206",
        ),
        (
            "Error de ownership: no se puede almacenar un tipo prestado ('borrow Tensor') en un struct.",
            "NK1206",
        ),
        (
            "Error de ownership: el parámetro 't' declara dos calificadores; especifica el modo de préstamo una sola vez.",
            "NK1209",
        ),
        (
            "Error de ownership: el método de interfaz 'm' no puede devolver un tipo prestado ('borrow').",
            "NK1206",
        ),
        (
            "Error de ownership: la función 'f' no puede devolver un tipo prestado ('borrow').",
            "NK1206",
        ),
        (
            "Error de ownership: no se puede promover una referencia prestada ('borrow') a un valor propio.",
            "NK1207",
        ),
        (
            "Error de ownership: no se puede convertir un préstamo compartido ('borrow') en un préstamo mutable exclusivo ('borrow mut').",
            "NK1207",
        ),
        (
            "Error de ownership: un recurso derivado de un préstamo no puede promocionarse a un argumento propietario; usa borrow/borrow mut o una operación Fresh.",
            "NK1207",
        ),
        (
            "Error de ownership: no se puede almacenar en una colección un recurso derivado de un préstamo.",
            "NK1206",
        ),
        (
            "Error de ownership: no se puede almacenar en un ADT un recurso derivado de un préstamo.",
            "NK1206",
        ),
        (
            "Error de ownership: no se puede almacenar en un struct un recurso derivado de un préstamo.",
            "NK1206",
        ),
        (
            "Error de ownership: un préstamo ('borrow' o 'borrow mut') no puede materializarse en una variable local; pásalo directamente como argumento de una llamada para mantenerlo call-scoped.",
            "NK1206",
        ),
        (
            "Error de ownership: no se puede materializar en una variable local un recurso derivado de un préstamo; usa una llamada directa o una operación que garantice un resultado Fresh.",
            "NK1206",
        ),
        (
            "Error de ownership: no se puede asignar a una variable local un recurso derivado de un préstamo.",
            "NK1206",
        ),
        (
            "Error de ownership: no se puede desestructurar con 'match' un recurso derivado de un préstamo; la v1 conserva la identidad solo a través de llamadas directas.",
            "NK1208",
        ),
        (
            "Error de linealidad: el closure no puede capturar la variable 'unique' 't'.",
            "NK1210",
        ),
        (
            "Error de linealidad: no se puede devolver un recurso derivado de un préstamo.",
            "NK1206",
        ),
    ];

    for (raw, expected_code) in cases {
        let classified = classify_static_error("typecheck", raw)
            .unwrap_or_else(|| panic!("expected classification for: {}", raw));
        assert_eq!(classified.0, *expected_code, "wrong code for: {}", raw);
        let msg_en = render(classified.0, &classified.1, Lang::En);
        let help_en = help(classified.0, &classified.1, Lang::En).unwrap_or_default();
        assert!(
            !msg_en.is_empty() && !help_en.is_empty(),
            "empty EN localization for {}",
            expected_code
        );
        assert!(
            msg_en.starts_with("Ownership error:") || msg_en.starts_with("Linearity error:"),
            "expected English message for {}, got: {}",
            expected_code,
            msg_en
        );
    }
}

#[test]
fn test_lsp_emits_real_nk_codes_for_lex_parse_and_typecheck() {
    let cases = [
        ("file:///lex.nk", "fn main() -> Int { let x = @ }", "NK0001"),
        ("file:///parse.nk", "fn main( { }", "NK010"),
        (
            "file:///typecheck.nk",
            "fn bad(borrow t: Tensor) -> Int { let saved = t\n return saved.length }",
            "NK1206",
        ),
        (
            "file:///upgrade.nk",
            "fn take_mut(borrow mut t: Tensor) -> Int { return t.length }\nfn bad(borrow t: Tensor) -> Int { return take_mut(t) }",
            "NK1207",
        ),
    ];

    for (uri, src, expected_prefix) in cases {
        let open_msg = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{}","languageId":"nokyma","version":1,"text":{}}}}}}}"#,
            uri,
            serde_json_escape(src)
        );
        let raw = send_lsp_messages(&[open_msg]);
        let frames = parse_lsp_frames(&raw);
        let pub_diag = frames
            .iter()
            .find(|f| f.contains("publishDiagnostics") && f.contains(uri))
            .unwrap_or_else(|| panic!("missing publishDiagnostics for {} in {}", uri, raw));
        assert!(
            !pub_diag.contains("\"code\":\"NK0000\""),
            "LSP must not emit NK0000 for {}: {}",
            uri,
            pub_diag
        );
        assert!(
            pub_diag.contains(&format!("\"code\":\"{}", expected_prefix)),
            "expected code prefix {} in {}",
            expected_prefix,
            pub_diag
        );
    }
}

fn serde_json_escape(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
