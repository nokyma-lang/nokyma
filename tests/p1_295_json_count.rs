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
