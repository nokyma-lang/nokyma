use nokyma_json::{Document, JsonVal, parse_document, parse_json_str};

#[test]
fn exact_digits_survive_nested_round_trip() {
    let source = r#"{"n":[9007199254740993,1e3,1.00000000000000000001,-9223372036854775808]}"#;
    let doc = parse_document(source).unwrap();
    let text = doc.to_canonical_string();
    assert_eq!(text, source.replace("1e3", "1000"));
    assert_eq!(parse_document(&text).unwrap(), doc);
    assert_eq!(parse_json_str("1e3"), Ok(JsonVal::Num(1000.0)));
}

#[test]
fn exact_decimal_conversion() {
    for (token, expected) in [
        ("1.25e2", Some(125)),
        ("0.00001e5", Some(1)),
        ("-1.0", Some(-1)),
        ("92233720368547758070e-1", Some(i64::MAX)),
        ("-9.223372036854775808e18", Some(i64::MIN)),
        ("1e-500", None),
        ("-9223372036854775809", None),
        ("1.00000000000000000001", None),
        ("0e999999999999999999999", Some(0)),
        ("1e999999999999999999999", None),
    ] {
        let Document::Num(n) = parse_document(token).unwrap() else {
            panic!()
        };
        assert_eq!(n.integer(), expected, "{token}");
        let raw = std::sync::Arc::new(format!(r#"{{"x":{token}}}"#));
        let (view, nodes) = nokyma_json::DocumentView::parse(&raw).unwrap();
        assert_eq!(nodes, 2);
        assert_eq!(view.get("x"), Some(&Document::Num(n)));
        assert_eq!(
            view.to_canonical_string(),
            parse_document(&raw).unwrap().to_canonical_string()
        );
    }
}

#[test]
fn validate_numbers_and_escaped_keys() {
    for input in [
        "1.",
        "01",
        "-01",
        "1e",
        "1e+",
        r#""\uD800""#,
        r#""\uDC00""#,
        r#""\u12🚀""#,
        "\"a\nb\"",
    ] {
        assert!(parse_document(input).is_err(), "{input}");
        assert!(parse_json_str(input).is_err(), "{input}");
    }
    let obj = parse_document(r#"{"\uD83D\uDE80":1,"🚀":2}"#).unwrap();
    assert_eq!(obj.to_canonical_string(), r#"{"🚀":2}"#);
}

#[test]
fn indexed_object_owns_input_and_matches_reference() {
    use nokyma_json::DocumentView;
    use std::sync::Arc;
    let raw = Arc::new(String::from(
        r#" { "🐾":9007199254740993, "a":1e3, "":-0, "z":-9223372036854775808 } "#,
    ));
    let reference = parse_document(&raw).unwrap();
    let (view, nodes) = DocumentView::parse(&raw).unwrap();
    drop(raw);
    assert!(matches!(view, DocumentView::Indexed(_)));
    assert_eq!(nodes, 5);
    assert_eq!(view.collection_len(), Some(4));
    let Document::Obj(fields) = &reference else {
        panic!()
    };
    for _ in 0..100 {
        for (k, v) in fields {
            assert_eq!(view.get(k), Some(v));
        }
        assert_eq!(view.get("absent"), None);
        assert_eq!(view.to_canonical_string(), reference.to_canonical_string());
    }
}

#[test]
fn bounded_view_falls_back_without_accepting_invalid_tails() {
    use nokyma_json::{DocumentView, parse_document_counted};
    use std::sync::Arc;
    let mut huge = String::with_capacity(8192);
    huge.push_str(r#"{"x":1}"#);
    let wide = format!(
        "{{{}}}",
        (0..17)
            .map(|i| format!(r#""k{i}":{i}"#))
            .collect::<Vec<_>>()
            .join(",")
    );
    for input in [
        huge,
        wide,
        r#"{"x":1,"x":2}"#.into(),
        r#"{"x":1,"\u0078":3}"#.into(),
        r#"{"x":1,"t":[1,{"u":true}]}"#.into(),
        r#"{"a":1,"b":1.5}"#.into(),
        r#"{"x":1,}"#.into(),
        r#"{"x":1}false"#.into(),
        r#"{"x":1,"y":01}"#.into(),
        r#"{"x":1,"y":-}"#.into(),
        r#"{"x":1,"bad":1e+}"#.into(),
        "{\"x\":1,\"bad\n\":2}".into(),
        r#"{"x":1,"y":"\q"}"#.into(),
    ] {
        let raw = Arc::new(input);
        match (DocumentView::parse(&raw), parse_document_counted(&raw)) {
            (Ok((DocumentView::Tree(tree), n)), Ok(expected)) => assert_eq!((tree, n), expected),
            (Err(a), Err(b)) => assert_eq!(a, b),
            _ => panic!("unexpected view for {raw}"),
        }
    }
}
