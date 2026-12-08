use t16_err_retry_backoff::backoff_schedule;

#[test]
fn t16_backoff() {
    assert_eq!(backoff_schedule(100, 500, 6, 1200), vec![100, 200, 400, 500]);
    assert_eq!(backoff_schedule(0, 500, 3, 1000), Vec::<i64>::new());
    assert_eq!(backoff_schedule(500, 100, 3, 1000), Vec::<i64>::new());
}
