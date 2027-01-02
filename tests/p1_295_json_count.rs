//! The aggregate quota is based on the retained tree, including for duplicate keys.
use nokyma_json::{parse_document, parse_document_counted};
use nokymac::runtime::vm::{ResourceBudget, TrackedJsonDoc, budget};

#[test]
fn retained_nodes_match_tree_and_exact_live_limit() {
    for (raw, expected) in [
        ("null", 1),
        ("[]", 1),
        ("{}", 1),
        (r#"[1,{"a":[true,null,"🐾"]}]"#, 7),
        (r#"{"a":[1,{"nested":[2,3]}],"\u0061":9007199254740993}"#, 2),
        (r#"{"a":1,"a":{"b":[1,2],"b":[0]},"c":[]}"#, 5),
        (
            r#"{"integer":-9223372036854775808,"decimal":0.1,"scaled":1e3}"#,
            4,
        ),
    ] {
        let reference = parse_document(raw).unwrap();
        let (doc, nodes) = parse_document_counted(raw).unwrap();
        assert_eq!(doc, reference);
        assert_eq!(nodes, expected, "{raw}");
        assert_eq!(nodes, budget::count_json_nodes(&reference));
        let bytes = budget::estimate_json_doc_bytes(&reference, raw.len(), expected);
        let short = ResourceBudget::new(bytes - 1);
        assert!(TrackedJsonDoc::with_budget(doc.clone(), raw.len(), nodes, Some(&short)).is_err());
        assert_eq!(short.snapshot().live_json_bytes, 0);
        let exact = ResourceBudget::new(bytes);
        let held = TrackedJsonDoc::with_budget(doc, raw.len(), nodes, Some(&exact)).unwrap();
        assert_eq!(exact.snapshot().live_json_bytes, bytes);
        drop(held);
        assert_eq!(exact.snapshot().live_json_bytes, 0);
    }
}

#[test]
fn invalid_unread_fields_and_trailing_content_still_fail() {
    for raw in [
        r#"{"id":42,"bad":01}"#,
        r#"{"id":42,"bad":"\q"}"#,
        r#"{"id":42,"b":[true,]}"#,
        r#"{"id":42}false"#,
        r#"{"a":1e+,"a":2}"#,
    ] {
        assert_eq!(
            parse_document_counted(raw).unwrap_err(),
            parse_document(raw).unwrap_err()
        );
    }
}

#[test]
fn vm_index_preserves_quota_ownership_and_child_values() {
    use nokymac::runtime::vm::{Value, VmLimits};
    use nokymac::stdlib::json_doc::try_call_json_doc;
    use std::sync::Arc;
    let input = Arc::new(String::from(r#"{"z":9007199254740993,"a":1e3}"#));
    let weak = Arc::downgrade(&input);
    let size = budget::estimate_json_doc_bytes(&parse_document(&input).unwrap(), input.len(), 3);
    let limits = VmLimits::default();
    let short = ResourceBudget::new(size - 1);
    let exact = ResourceBudget::new(size);
    let args = [Value::String(input)];
    assert!(
        try_call_json_doc("json_parse", &args, &limits, Some(&short))
            .unwrap()
            .is_err()
    );
    assert_eq!(short.snapshot().live_json_bytes, 0);
    let Value::Enum(result) = try_call_json_doc("json_parse", &args, &limits, Some(&exact))
        .unwrap()
        .unwrap()
    else {
        panic!()
    };
    drop(args);
    assert!(weak.upgrade().is_some());
    let doc = &result.args[0];
    let call = |name: &str, args: &[Value]| {
        try_call_json_doc(name, args, &limits, None)
            .unwrap()
            .unwrap()
    };
    assert!(matches!(
        call("jdoc_len", std::slice::from_ref(doc)),
        Value::Int(2)
    ));
    let Value::String(text) = call("jdoc_to_json", std::slice::from_ref(doc)) else {
        panic!()
    };
    assert_eq!(text.as_str(), r#"{"a":1000,"z":9007199254740993}"#);
    let child = call("jdoc_get", &[doc.clone(), Value::str("z")]);
    assert_eq!(exact.snapshot().live_json_bytes, size);
    drop(result);
    assert!(weak.upgrade().is_none());
    assert_eq!(exact.snapshot().live_json_bytes, 0);
    let Value::String(text) = call("jdoc_to_json", &[child]) else {
        panic!()
    };
    assert_eq!(text.as_str(), "9007199254740993");
}
