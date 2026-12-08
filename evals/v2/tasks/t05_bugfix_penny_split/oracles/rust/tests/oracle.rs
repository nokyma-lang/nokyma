use t05_bugfix_penny_split::split_cents;

#[test]
fn t05_split() {
    assert_eq!(split_cents(100, 3), vec![34, 33, 33]);
    assert_eq!(split_cents(5, 3), vec![2, 2, 1]);
    assert_eq!(split_cents(100, 0), Vec::<i64>::new());
    assert_eq!(split_cents(-10, 2), Vec::<i64>::new());
}
