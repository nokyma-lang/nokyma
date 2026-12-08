use t08_bugfix_csv_unescape::parse_csv_row;

#[test]
fn t08_csv() {
    assert_eq!(
        parse_csv_row(r#"sku_1,"Cat, Small","He said ""hi""",,42"#),
        vec!["sku_1", "Cat, Small", r#"He said "hi""#, "", "42"]
    );
}
