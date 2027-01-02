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
